import React, { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api } from "./api";
import type { Proxy, Profile, Rule, Config, Snapshot, Check, LocalProxy, ProcessIdentity, EngineSetupStatus } from "./types";
import { BotProxies, BotProxyFields } from "./BotProxies";
import { RunningApplications } from "./RunningApplications";
import { EngineSetup, engineSetupActive } from "./EngineSetup";
import { Updater } from "./Updater";
import "./style.css";
type Tab = "profiles" | "proxies" | "local_proxies" | "applications" | "rules" | "settings";
type Edit =
  | { kind: "proxies"; value: Proxy }
  | { kind: "profiles"; value: Profile }
  | { kind: "local_proxies"; value: LocalProxy }
  | { kind: "rules"; value: Rule };
const labels: Record<Tab, string> = {
  profiles: "Browser profiles",
  proxies: "Danh sách proxy",
  local_proxies: "Proxy cho bot",
  applications: "Ứng dụng đang mở",
  rules: "Định tuyến ứng dụng",
  settings: "Cài đặt engine",
};
const empty: Config = { proxies: [], profiles: [], rules: [], engine_path: "", local_proxies: [] };
function App() {
  const [tab, setTab] = useState<Tab>("profiles");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState("");
  const [acting, setBusy] = useState(false);
  const [engineSetup, setEngineSetup] = useState<EngineSetupStatus | null>(null);
  const busy = acting || engineSetupActive(engineSetup);
  const [edit, setEdit] = useState<Edit | null>(null);
  const [checks, setChecks] = useState<Record<string, Check>>({});
  const cfg = snapshot?.config ?? empty;
  const editingProxy = edit?.kind === "proxies" && cfg.proxies.some(p => p.id === edit.value.id);
  const directProfiles = snapshot?.running.filter(run => !cfg.profiles.some(p => p.id === run.id)) ?? [];
  const directPorts = Object.entries(snapshot?.direct_ports ?? {});
  const locked = !!snapshot?.engine_running || !!snapshot?.running.length;
  useEffect(() => {
    let mounted = true;
    const poll = async () => {
      try {
        const [s, setup] = await Promise.allSettled([api.snapshot(), api.engineSetupStatus()]);
        if (mounted) {
          if (s.status === "fulfilled") {
            setSnapshot(s.value);
            if (s.value.engine_error) setError(s.value.engine_error);
          } else { setError(String(s.reason)); }
          if (setup.status === "fulfilled") setEngineSetup(setup.value);
        }
      } catch (e) {
        if (mounted) setError(String(e));
      }
    };
    void poll();
    const id = window.setInterval(poll, 2500);
    return () => {
      mounted = false;
      window.clearInterval(id);
    };
  }, []);
  async function act(fn: () => Promise<Snapshot>, close = false) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const next = await fn();
      setSnapshot(next);
      if (next.engine_error) setError(next.engine_error);
      if (close) setEdit(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const save = (next: Config, close = false) =>
    act(() => api.save(next), close);
  async function installEngine() {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      setEngineSetup(await api.installEngine());
      setSnapshot(await api.snapshot());
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  async function applyApplication(application: ProcessIdentity, proxyId: string, restart: boolean) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const result = await api.applyApplicationProxy(application, proxyId, restart);
      setSnapshot(result.snapshot);
      if (result.warning) {
        setError(result.warning);
        return;
      }
      return result.message;
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  async function runInBackground() {
    try {
      await api.runInBackground();
    } catch (e) {
      setError(String(e));
    }
  }
  function create() {
    const id = crypto.randomUUID();
    const proxy_id = cfg.proxies[0]?.id ?? "";
    if (tab === "local_proxies") {
      let port = 10801;
      while ((cfg.local_proxies.some(p => p.port === port) || directPorts.some(([, p]) => p === port)) && port < 65535) port++;
      setEdit({ kind: "local_proxies", value: { id, name: "", port, proxy_id } });
    }
    if (tab === "proxies")
      setEdit({
        kind: "proxies",
        value: {
          id,
          name: "",
          protocol: "socks5",
          host: "",
          port: 1080,
          username: "",
          password: "",
        },
      });
    if (tab === "profiles")
      setEdit({
        kind: "profiles",
        value: {
          id,
          name: "",
          executable:
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
          proxy_id,
        },
      });
    if (tab === "rules")
      setEdit({
        kind: "rules",
        value: {
          id,
          executable: "",
          proxy_id,
          enabled: true,
          udp: cfg.proxies[0]?.protocol === "socks5",
        },
      });
  }
  function commit() {
    if (!edit) return;
    const upsert = <T extends { id: string }>(items: T[], value: T) =>
      items.some((x) => x.id === value.id)
        ? items.map((x) => (x.id === value.id ? value : x))
        : [...items, value];
    if (edit.kind === "proxies") {
      const v = edit.value;
      if (editingProxy) {
        void act(async () => {
          const result = await api.editProxy(v);
          clearCheck(v.id);
          return result;
        }, true);
      } else void save({ ...cfg, proxies: upsert(cfg.proxies, v) }, true);
    }
    if (edit.kind === "profiles")
      void save({ ...cfg, profiles: upsert(cfg.profiles, edit.value) }, true);
    if (edit.kind === "local_proxies")
      void save({ ...cfg, local_proxies: upsert(cfg.local_proxies, edit.value) }, true);
    if (edit.kind === "rules")
      void save({ ...cfg, rules: upsert(cfg.rules, edit.value) }, true);
  }
  function removeApplicationProxy(rule: Rule) {
    if (busy) return;
    const active = snapshot?.engine_running && rule.enabled;
    const otherActive = cfg.rules.some(r => r.enabled && r.id !== rule.id);
    const impact = !active ? "Chỉ xóa quy tắc đã lưu." : otherActive
      ? "RouteLab sẽ khởi động lại engine. Các ứng dụng khác có thể bị gián đoạn hoặc kết nối trực tiếp trong lúc chuyển."
      : "Đây là quy tắc cuối đang bật. RouteLab sẽ tự dừng engine.";
    const effect = active ? "Mọi cửa sổ của ứng dụng sẽ dùng lại kết nối mạng mặc định. " : "";
    if (window.confirm(`Xóa quy tắc định tuyến cho ${rule.executable}?\n\n${effect}${impact}\n\nProxy vẫn được giữ trong Danh sách proxy.`)) {
      void act(() => api.removeApplicationProxy(rule));
    }
  }
  function deleteProxy(proxy: Proxy) {
    const rules = cfg.rules.filter(r => r.proxy_id === proxy.id);
    const profiles = cfg.profiles.filter(p => p.proxy_id === proxy.id);
    const ports = cfg.local_proxies.filter(p => p.proxy_id === proxy.id);
    const impact = [`Xóa proxy “${proxy.name}” (${proxy.host}:${proxy.port})?`];
    if (rules.length) impact.push("Xóa quy tắc của " + rules.map(r => r.executable.split(/[\\/]/).pop()).join(", ") + ".");
    if (profiles.length) impact.push("Xóa cấu hình profile " + profiles.map(p => p.name).join(", ") + ". Dữ liệu trên ổ đĩa được giữ lại.");
    if (ports.length) impact.push("Xóa cấu hình cổng bot " + ports.map(p => p.port).join(", ") + ".");
    if (rules.length || profiles.length || ports.length) impact.push("Các kết nối mới của ứng dụng liên quan sẽ dùng mạng mặc định.");
    if (profiles.some(p => snapshot?.running.some(b => b.id === p.id)) || ports.some(p => snapshot?.local_running.includes(p.id))) {
      impact.push("Profile và cổng bot đang chạy sẽ kết nối trực tiếp qua cổng tạm đến khi dừng hoặc thoát RouteLab.");
    }
    if (snapshot?.engine_running && rules.some(r => r.enabled)) {
      impact.push(cfg.rules.some(r => r.enabled && r.proxy_id !== proxy.id)
        ? "Engine sẽ khởi động lại. Các ứng dụng khác có thể tạm kết nối trực tiếp."
        : "RouteLab sẽ tự dừng engine.");
    }
    if (window.confirm(impact.join("\n\n"))) void act(async () => {
      const result = await api.deleteProxy(proxy.id);
      clearCheck(proxy.id);
      return result;
    });
  }
  function remove(kind: "profiles" | "local_proxies", id: string) {
    if (
      !window.confirm(
        "Xóa cấu hình đã chọn? Dữ liệu Chrome trên ổ đĩa sẽ được giữ lại.",
      )
    )
      return;
    const next = { ...cfg, [kind]: cfg[kind].filter((x) => x.id !== id) };
    void save(next);
  }
  function clearCheck(id: string) {
    setChecks((old) => {
      const n = { ...old };
      delete n[id];
      return n;
    });
  }
  async function check(id: string) {
    if (busy) return;
    setBusy(true);
    setError("");
    clearCheck(id);
    try {
      const result = await api.check(id);
      setChecks((old) => ({ ...old, [id]: result }));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const proxyName = (id: string) =>
    cfg.proxies.find((p) => p.id === id)?.name ?? "—";
  return (
    <div className="shell">
      <aside>
        <div className="brand">
          <div className="logo">↗</div>
          <div>
            RouteLab<small>PROXY WORKSPACE</small>
          </div>
        </div>
        <div className="nav-label">WORKSPACE</div>
        {(Object.keys(labels) as Tab[]).map((t, i) => (
          <button
            key={t}
            className={"nav " + (tab === t ? "selected" : "")}
            onClick={() => {
              setTab(t);
              setEdit(null);
            }}
          >
            <span>{["◫", "◎", "⇥", "▣", "⇄", "⚙"][i]}</span>
            {labels[t]}
          </button>
        ))}
        <div className="aside-bottom">
          <span
            className={"dot " + (snapshot?.engine_running ? "green" : "")}
          ></span>{" "}
          {snapshot?.engine_running
            ? "Engine process đang chạy"
            : "Engine đã dừng"}
          <Updater active={!snapshot || busy || locked || !!snapshot.local_running.length} />
          <small>Bấm X để chạy nền. Mở lại hoặc thoát từ khay hệ thống.</small>
        </div>
      </aside>
      <main>
        <header>
          <div>
            <p className="eyebrow">NETWORK MANAGEMENT</p>
            <h1>{labels[tab]}</h1>
            <p className="subtitle">
              Quản lý luồng kết nối độc lập cho từng ứng dụng.
            </p>
          </div>
          <button
            disabled={!snapshot || busy}
            onClick={() => void runInBackground()}
            title="Ẩn cửa sổ xuống khay hệ thống, giữ các proxy đang chạy"
          >
            Chạy nền
          </button>
        </header>
        <div className="stats">
          <article>
            <span>Proxy đã lưu</span>
            <strong>{cfg.proxies.length}</strong>
          </article>
          <article>
            <span>Profile hoạt động</span>
            <strong>
              {snapshot?.running.length ?? 0}
              <small> / {cfg.profiles.length + directProfiles.length}</small>
            </strong>
          </article>
          <article>
            <span>{tab === "local_proxies" ? "Cổng bot đang bật" : "Rules bật"}</span>
            <strong>{tab === "local_proxies" ? snapshot?.local_running.length ?? 0 : cfg.rules.filter((r) => r.enabled).length}</strong>
          </article>
        </div>
        {error && (
          <div role="alert" className="alert">
            {error}
            <button onClick={() => setError("")}>×</button>
          </div>
        )}
        {!snapshot && (
          <div className="notice">
            Đang kết nối backend Tauri… Nếu mở bằng trình duyệt thường, các thao
            tác native sẽ không chạy.
          </div>
        )}
        {tab === "applications" && (!cfg.engine_path || !engineSetup?.environment?.driver_installed || engineSetupActive(engineSetup)) && <EngineSetup status={engineSetup} disabled={busy || locked || !!snapshot?.local_running.length || !snapshot} install={() => void installEngine()} />}
        {tab === "applications" && snapshot && <RunningApplications snapshot={snapshot} busy={busy} apply={applyApplication} removeProxy={removeApplicationProxy} />}
        {tab !== "settings" && tab !== "applications" && (
          <section className="panel">
            <div className="panel-heading">
              <div>
                <h2>{labels[tab]}</h2>
                <p>
                  {tab === "profiles"
                    ? "Mỗi profile có thư mục dữ liệu và SOCKS5 relay riêng."
                    : tab === "proxies"
                      ? "SOCKS5 và HTTP CONNECT · xác thực tùy chọn."
                      : tab === "local_proxies"
                        ? "Cổng cố định cho Chrome do Playwright / Selenium hoặc bot tự mở."
                      : "Quy tắc theo đường dẫn EXE · cần Windows Packet Filter."}
                </p>
              </div>
              <button
                className="primary"
                onClick={create}
                disabled={
                  locked ||
                  busy ||
                  !snapshot ||
                  (tab !== "proxies" && !cfg.proxies.length)
                }
              >
                ＋ Thêm mới
              </button>
            </div>
            {tab === "local_proxies" && directPorts.map(([id, port]) => <div className="notice inline" key={id}>
              Cổng tạm 127.0.0.1:{port} đang dùng mạng mặc định.{" "}
              <button disabled={busy} onClick={() => void act(() => api.stopLocalProxy(id))}>Tắt cổng</button>
            </div>)}
            {tab === "local_proxies" && <BotProxies
              config={cfg}
              running={snapshot?.local_running ?? []}
              busy={busy}
              locked={locked}
              edit={value => setEdit({ kind: "local_proxies", value })}
              remove={id => remove("local_proxies", id)}
              toggle={(id, active) => void act(() => active ? api.stopLocalProxy(id) : api.startLocalProxy(id))}
            />}
            {tab === "profiles" && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>Profile</th>
                      <th>Proxy</th>
                      <th>Trạng thái</th>
                      <th>Thao tác</th>
                    </tr>
                  </thead>
                  <tbody>
                    {directProfiles.map(run => <tr key={run.id}>
                      <td>Phiên tạm · PID {run.pid}</td><td>Mạng mặc định</td><td>Đang chạy</td>
                      <td><button disabled={busy} onClick={() => void act(() => api.stopProfile(run.id))}>Dừng</button></td>
                    </tr>)}
                    {cfg.profiles.map((p) => {
                      const run = snapshot?.running.find((r) => r.id === p.id);
                      return (
                        <tr key={p.id}>
                          <td>
                            <b>{p.name}</b>
                            <small className="path">{p.executable}</small>
                          </td>
                          <td>{proxyName(p.proxy_id)}</td>
                          <td>
                            <span className={"status " + (run ? "active" : "")}>
                              {run ? "PID " + run.pid : "Đã dừng"}
                            </span>
                            {run && <small>127.0.0.1:{run.port}</small>}
                          </td>
                          <td>
                            <div className="actions">
                              <button
                                disabled={busy}
                                className={run ? "" : "primary"}
                                onClick={() =>
                                  void act(() =>
                                    run
                                      ? api.stopProfile(p.id)
                                      : api.startProfile(p.id),
                                  )
                                }
                              >
                                {run ? "Dừng" : "Mở"}
                              </button>
                              <button
                                disabled={locked || busy}
                                onClick={() =>
                                  setEdit({ kind: "profiles", value: p })
                                }
                              >
                                Sửa
                              </button>
                              <button
                                disabled={locked || busy}
                                onClick={() => remove("profiles", p.id)}
                              >
                                Xóa
                              </button>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                {!cfg.profiles.length && !directProfiles.length && (
                  <div className="empty">
                    <div>◫</div>
                    <b>Chưa có browser profile</b>
                    <p>
                      Thêm proxy trước, sau đó tạo profile Chrome, Edge hoặc
                      Brave.
                    </p>
                  </div>
                )}
              </div>
            )}
            {tab === "proxies" && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>Tên / endpoint</th>
                      <th>Protocol</th>
                      <th>IP kiểm tra</th>
                      <th>Thao tác</th>
                    </tr>
                  </thead>
                  <tbody>
                    {cfg.proxies.map((p) => (
                      <tr key={p.id}>
                        <td>
                          <b>{p.name}</b>
                          <small>
                            {p.host}:{p.port}
                          </small>
                        </td>
                        <td>
                          {p.protocol === "socks5" ? "SOCKS5" : "HTTP CONNECT"}
                          <small>
                            {p.username ? "Có xác thực" : "Không xác thực"}
                          </small>
                        </td>
                        <td>
                          {checks[p.id] ? (
                            <>
                              <b>{checks[p.id].ip}</b>
                              <small>{checks[p.id].elapsed_ms} ms</small>
                            </>
                          ) : (
                            "Chưa kiểm tra"
                          )}
                        </td>
                        <td>
                          <div className="actions">
                            <button
                              disabled={busy}
                              onClick={() => void check(p.id)}
                            >
                              Kiểm tra
                            </button>
                            <button
                              disabled={busy}
                              onClick={() =>
                                setEdit({
                                  kind: "proxies",
                                  value: { ...p, password: "" },
                                })
                              }
                            >
                              Sửa
                            </button>
                            <button
                              disabled={busy}
                              onClick={() => deleteProxy(p)}
                            >
                              Xóa
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {!cfg.proxies.length && (
                  <div className="empty">
                    <div>◎</div>
                    <b>Chưa có proxy</b>
                    <p>
                      Nhập địa chỉ, cổng và thông tin xác thực của proxy bạn sở
                      hữu.
                    </p>
                  </div>
                )}
              </div>
            )}
            {tab === "rules" && (
              <>
                <div className="table-wrap">
                  <table>
                    <thead>
                      <tr>
                        <th>Ứng dụng</th>
                        <th>Proxy</th>
                        <th>Lưu lượng</th>
                        <th>Thao tác</th>
                      </tr>
                    </thead>
                    <tbody>
                      {cfg.rules.map((r) => (
                        <tr key={r.id}>
                          <td>
                            <b>{r.executable.split(/[\\/]/).pop()}</b>
                            <small className="path">{r.executable}</small>
                          </td>
                          <td>{proxyName(r.proxy_id)}</td>
                          <td>
                            <span
                              className={
                                "status " + (r.enabled ? "active" : "")
                              }
                            >
                              {r.enabled ? "Bật" : "Tắt"}
                            </span>
                            <small>TCP{r.udp ? " + UDP" : ""}</small>
                          </td>
                          <td>
                            <div className="actions">
                              <button
                                disabled={locked || busy}
                                onClick={() =>
                                  setEdit({ kind: "rules", value: r })
                                }
                              >
                                Sửa
                              </button>
                              <button
                                disabled={busy}
                                onClick={() => removeApplicationProxy(r)}
                              >
                                Xóa
                              </button>
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {!cfg.rules.length && (
                    <div className="empty">
                      <div>⇄</div>
                      <b>Chưa có quy tắc</b>
                      <p>
                        Thêm đường dẫn đầy đủ của một file EXE và chọn proxy.
                      </p>
                    </div>
                  )}
                </div>
              </>
            )}
          </section>
        )}
        {tab === "settings" && (
          <section className="panel settings">
            <EngineSetup status={engineSetup} disabled={busy || locked || !!snapshot?.local_running.length || !snapshot} install={() => void installEngine()} />
            <h2>Engine định tuyến Windows</h2>
            <p>
              RouteLab tự nhận diện ProxiFyre, chuẩn bị driver và lưu đường dẫn khi mở ứng dụng.
            </p>
            <details><summary>Thông tin engine</summary><p className="path">{cfg.engine_path || "Đang tự nhận diện…"}</p></details>
            <hr />
            <p className="notice">
              RouteLab tự sao lưu cấu hình ProxiFyre có sẵn và khôi phục khi dừng.
              Khi engine dừng, ứng dụng có thể kết nối trực tiếp.
            </p>
            <div className="actions">
              <button
                className="primary"
                disabled={
                  busy ||
                  !!snapshot?.engine_running ||
                  !cfg.engine_path ||
                  !cfg.rules.some((r) => r.enabled)
                }
                onClick={() => void act(api.startEngine)}
              >
                Khởi chạy engine
              </button>
              <button
                disabled={busy || !snapshot?.engine_running}
                onClick={() => void act(api.stopEngine)}
              >
                Dừng engine
              </button>
            </div>
            <p>
              Khi bật engine, RouteLab kiểm tra proxy của các quy tắc trình duyệt chỉ dùng TCP
              và làm mới kết nối sau khi ProxiFyre mở cổng. Tác vụ mạng đang chạy có thể bị gián đoạn.
              Xem số kết nối trong mục Ứng dụng đang mở và kiểm tra IP trong trình duyệt.
            </p>
          </section>
        )}
      </main>
      {edit && (
        <div className="overlay">
          <form
            className="modal"
            onSubmit={(e) => {
              e.preventDefault();
              commit();
            }}
          >
            <h2>
              {edit.kind === "proxies"
                ? "Cấu hình proxy"
                : edit.kind === "profiles"
                  ? "Cấu hình profile"
                  : edit.kind === "local_proxies"
                    ? "Proxy cho bot / profile có sẵn"
                  : "Quy tắc ứng dụng"}
            </h2>
            {edit.kind === "local_proxies" && <BotProxyFields
              value={edit.value}
              running={snapshot?.local_running.includes(edit.value.id) ?? false}
              proxies={cfg.proxies}
              onChange={value => setEdit({ kind: "local_proxies", value })}
            />}
            {edit.kind === "proxies" && (
              <>
                <label>
                  Tên
                  <input
                    required
                    value={edit.value.name}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, name: e.target.value },
                      })
                    }
                  />
                </label>
                <label>
                  Protocol
                  <select
                    value={edit.value.protocol}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: {
                          ...edit.value,
                          protocol: e.target.value as Proxy["protocol"],
                        },
                      })
                    }
                  >
                    <option value="socks5">SOCKS5</option>
                    <option value="http_connect">
                      HTTP CONNECT (không TLS tới proxy)
                    </option>
                  </select>
                </label>
                <div className="fields">
                  <label>
                    Host / IP
                    <input
                      required
                      value={edit.value.host}
                      onChange={(e) =>
                        setEdit({
                          ...edit,
                          value: { ...edit.value, host: e.target.value },
                        })
                      }
                    />
                  </label>
                  <label>
                    Port
                    <input
                      required
                      type="number"
                      min="1"
                      max="65535"
                      value={edit.value.port}
                      onChange={(e) =>
                        setEdit({
                          ...edit,
                          value: {
                            ...edit.value,
                            port: Number(e.target.value),
                          },
                        })
                      }
                    />
                  </label>
                </div>
                <label>
                  Username
                  <input
                    value={edit.value.username}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, username: e.target.value },
                      })
                    }
                  />
                </label>
                <label>
                  Password (chỉ giữ trong phiên)
                  <input
                    type="password"
                    autoComplete="new-password"
                    value={edit.value.password ?? ""}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, password: e.target.value },
                      })
                    }
                  />
                </label>
                <small>
                  Phải nhập lại password sau khi mở lại RouteLab. Bỏ trống sẽ
                  giữ password cũ trong phiên nếu endpoint không đổi.
                </small>
                {editingProxy && edit.value.protocol === "http_connect" && cfg.rules.some(r => r.proxy_id === edit.value.id && r.udp) &&
                  <small>HTTP CONNECT chỉ hỗ trợ TCP. Khi lưu, các quy tắc dùng proxy này sẽ chuyển sang TCP.</small>}
                {editingProxy && snapshot?.engine_running && cfg.rules.some(r => r.enabled && r.proxy_id === edit.value.id) &&
                  <small>Đổi kết nối có thể khiến engine khởi động lại. Trong lúc đó, ứng dụng có thể tạm dùng mạng trực tiếp.</small>}
              </>
            )}
            {edit.kind === "profiles" && (
              <>
                <label>
                  Tên profile
                  <input
                    required
                    value={edit.value.name}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, name: e.target.value },
                      })
                    }
                  />
                </label>
                <label>
                  Đường dẫn Chrome / Edge / Brave
                  <input
                    required
                    value={edit.value.executable}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, executable: e.target.value },
                      })
                    }
                  />
                </label>
                <label>
                  Proxy
                  <select
                    required
                    value={edit.value.proxy_id}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, proxy_id: e.target.value },
                      })
                    }
                  >
                    <option value="">Chọn proxy</option>
                    {cfg.proxies.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
            {edit.kind === "rules" && (
              <>
                <label>
                  Đường dẫn EXE tuyệt đối
                  <input
                    required
                    value={edit.value.executable}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, executable: e.target.value },
                      })
                    }
                    placeholder="C:\\Apps\\example.exe"
                  />
                </label>
                <label>
                  Proxy
                  <select
                    required
                    value={edit.value.proxy_id}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: {
                          ...edit.value,
                          proxy_id: e.target.value,
                          udp:
                            cfg.proxies.find((p) => p.id === e.target.value)
                              ?.protocol === "socks5" && edit.value.udp,
                        },
                      })
                    }
                  >
                    <option value="">Chọn proxy</option>
                    {cfg.proxies.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={edit.value.enabled}
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, enabled: e.target.checked },
                      })
                    }
                  />{" "}
                  Bật rule
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={edit.value.udp}
                    disabled={
                      cfg.proxies.find((p) => p.id === edit.value.proxy_id)
                        ?.protocol !== "socks5"
                    }
                    onChange={(e) =>
                      setEdit({
                        ...edit,
                        value: { ...edit.value, udp: e.target.checked },
                      })
                    }
                  />{" "}
                  UDP (proxy phải hỗ trợ UDP ASSOCIATE)
                </label>
              </>
            )}
            {error && (
              <p role="alert" className="alert">
                {error}
              </p>
            )}
            <div className="actions modal-actions">
              <button
                type="button"
                disabled={busy}
                onClick={() => setEdit(null)}
              >
                Hủy
              </button>
              <button
                className="primary"
                disabled={busy || (locked && !editingProxy)}
                type="submit"
              >
                {editingProxy ? (busy ? "Đang cập nhật…" : "Lưu và cập nhật") : "Lưu cấu hình"}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);

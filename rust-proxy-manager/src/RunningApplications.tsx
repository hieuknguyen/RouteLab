import { useEffect, useState } from "react";
import { api } from "./api";
import type { ApplicationList, ProcessIdentity, Rule, RunningApplication, Snapshot } from "./types";

const samePath = (a: string, b: string) => a.replaceAll("/", "\\").toLowerCase() === b.replaceAll("/", "\\").toLowerCase();
const key = (app: ProcessIdentity) => `${app.pid}:${app.created_at}`;

function BrowserCheck() {
  const [link, setLink] = useState("");
  async function copyLink() {
    const url = `https://api.ipify.org/?format=json&check=${crypto.randomUUID()}`;
    try {
      await navigator.clipboard.writeText(url);
      setLink("copied");
    } catch {
      setLink(url);
    }
  }
  return <>
    <button onClick={() => void copyLink()}>Sao chép link kiểm tra IP</button>
    {link && link !== "copied" && <input aria-label="Link kiểm tra IP" readOnly value={link} onFocus={e => e.target.select()} />}
    <p className="app-hint" role="status">{link === "copied" ? "Đã sao chép. " : ""}Dán link vào tab mới của trình duyệt đã chọn để xem IP. Nếu trang báo ERR_QUIC_PROTOCOL_ERROR, thử tải lại bằng Ctrl + Shift + R. RouteLab chặn UDP khi dùng proxy TCP.</p>
  </>;
}

export function RunningApplications({ snapshot, busy, apply, removeProxy }: {
  snapshot: Snapshot;
  busy: boolean;
  removeProxy: (rule: Rule) => void;
  apply: (app: ProcessIdentity, proxyId: string, restart: boolean) => Promise<string | undefined>;
}) {
  const [list, setList] = useState<ApplicationList | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [search, setSearch] = useState("");
  const [selected, setSelected] = useState<RunningApplication | null>(null);
  const [proxyId, setProxyId] = useState("");
  const [message, setMessage] = useState("");
  const { config } = snapshot;
  useEffect(() => {
    let active = true;
    api.runningApplications().then(value => { if (active) setList(value); })
      .catch(e => { if (active) setError(String(e)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, []);
  async function refresh() {
    setLoading(true);
    setError("");
    setMessage("");
    try {
      const value = await api.runningApplications();
      setList(value);
      setSelected(previous => value.applications.find(app => previous && key(app) === key(previous) && samePath(app.executable, previous.executable)) ?? null);
    } catch (e) { setError(String(e)); }
    finally { setLoading(false); }
  }
  const rule = selected ? config.rules.find(r => samePath(r.executable, selected.executable)) : undefined;
  const currentProxy = rule ? config.proxies.find(p => p.id === rule.proxy_id) : undefined;
  const stats = snapshot.engine_running && rule?.enabled && !rule.udp ? snapshot.relay_stats[rule.id] : undefined;
  useEffect(() => { if (!snapshot.engine_running) setMessage(""); }, [snapshot.engine_running]);
  const chosenProxy = config.proxies.find(p => p.id === proxyId);
  const visible = list?.applications.filter(app => `${app.name} ${app.pid} ${app.executable} ${app.window_titles.join(" ")}`.toLowerCase().includes(search.toLowerCase())) ?? [];
  function select(app: RunningApplication) {
    setSelected(app);
    const saved = config.rules.find(r => samePath(r.executable, app.executable));
    setProxyId(saved?.proxy_id ?? config.proxies[0]?.id ?? "");
    setMessage("");
  }
  async function submit() {
    if (!selected || !chosenProxy) return;
    setMessage("");
    const result = await apply({ pid: selected.pid, created_at: selected.created_at, executable: selected.executable }, proxyId, true);
    if (result) setMessage(result);
  }
  return <section className="panel running-apps">
    <div className="panel-heading">
      <div><h2>Chọn ứng dụng đang mở</h2><p>Chọn cửa sổ, xác nhận đúng EXE rồi áp dụng proxy TCP.</p></div>
      <button disabled={loading || busy} onClick={() => void refresh()}>{loading ? "Đang đọc…" : "Làm mới"}</button>
    </div>
    <div className="notice inline">
      Quy tắc áp dụng cho <b>mọi tiến trình cùng đường dẫn EXE</b>, kể cả các cửa sổ và profile Chrome khác. PID dùng để xác minh ứng dụng được chọn; engine không tách từng PID hoặc cửa sổ.
      Chỉ TCP được định tuyến. Với Chrome/Edge/Brave, RouteLab tự chặn UDP/QUIC và làm mới kết nối mạng, giữ nguyên tab. DNS hệ thống vẫn có thể đi trực tiếp. Chưa có kill switch.
    </div>
    {list && !list.elevated && <div className="notice inline">RouteLab chưa nhận quyền Administrator. Mở lại ứng dụng và chấp nhận yêu cầu UAC của Windows để áp dụng.</div>}
    {!config.engine_path && <div className="notice inline">RouteLab đang tự chuẩn bị engine. Khi sẵn sàng, bạn chỉ cần chọn ứng dụng và proxy.</div>}
    {error && <div className="notice inline" role="alert">{error}</div>}
    <div className="app-picker">
      <div>
        <label>Tìm ứng dụng<input value={search} onChange={e => setSearch(e.target.value)} placeholder="Tên cửa sổ, EXE hoặc PID" /></label>
        <p className="app-hint">{visible.length} ứng dụng · chỉ hiện cửa sổ có tiêu đề và đọc được đường dẫn.</p>
        <div className="app-list" aria-label="Ứng dụng đang mở">
          {visible.map(app => <button key={key(app)} disabled={busy} className={"app-choice " + (selected && key(selected) === key(app) ? "chosen" : "")} aria-pressed={!!selected && key(selected) === key(app)} onClick={() => select(app)}>
            <b>{app.name} <span>PID {app.pid}</span></b>
            <small>{app.window_titles.join(" · ")}</small>
            <small className="path">{app.executable}</small>
          </button>)}
          {!loading && !visible.length && <p className="app-hint">Không có ứng dụng phù hợp. Mở cửa sổ ứng dụng rồi bấm Làm mới.</p>}
        </div>
      </div>
      <div className="app-target">
        <h3>{selected ? selected.name : "Chưa chọn ứng dụng"}</h3>
        {selected && <><p>PID {selected.pid} · {selected.window_titles.join(" · ")}</p><p className="path">{selected.executable}</p>
          <p>{snapshot.engine_running && rule?.enabled ? `Quy tắc đang bật: ${currentProxy?.name ?? "—"}` : rule ? `Quy tắc đã lưu: ${currentProxy?.name ?? "—"}` : "Không có quy tắc RouteLab cho ứng dụng này."}</p></>}
        <label>Proxy muốn dùng<select value={proxyId} disabled={busy || !selected} onChange={e => { setProxyId(e.target.value); setMessage(""); }}>
          <option value="">Chọn proxy</option>{config.proxies.map(p => <option key={p.id} value={p.id}>{p.name} · {p.host}:{p.port}</option>)}
        </select></label>
        {!config.proxies.length && <p>Thêm proxy trong Danh sách proxy trước.</p>}
        {rule?.udp && <p>Áp dụng tại đây sẽ chuyển quy tắc này từ TCP + UDP sang chỉ TCP.</p>}
        <div className="actions">
          <button className="primary" disabled={busy || loading || !selected || !chosenProxy || !list?.elevated || !config.engine_path} onClick={() => void submit()}>{busy ? "Đang xử lý…" : "Áp dụng proxy cho ứng dụng"}</button>
          {rule && <button disabled={busy || loading} onClick={() => removeProxy(rule)}>{snapshot.engine_running && rule.enabled ? "Dùng IP mặc định" : "Xóa quy tắc"}</button>}
        </div>
        <p className="app-hint">RouteLab kiểm tra proxy trước khi áp dụng. Khi đổi proxy trình duyệt, các kết nối mạng cũ được làm mới tự động; tải xuống hoặc tác vụ mạng đang chạy có thể bị gián đoạn. Tải lại trang kiểm tra IP sau khi hoàn tất. Dừng engine sẽ gỡ quy tắc UDP tạm.</p>
        {snapshot.engine_running && rule && message && <div className="app-success" role="status">{message}</div>}
        {stats && selected && <>
          <p><b>{stats.connected > 0 ? `${stats.connected} kết nối TCP đã mở qua proxy ${currentProxy?.name ?? ""}.` : "Chưa ghi nhận kết nối TCP nào qua proxy của ứng dụng này."}</b> {stats.failed > 0 && `${stats.failed} lần kết nối thất bại.`}</p>
          {rule && /^(chrome|msedge|brave)\.exe$/i.test(selected.name) && <>
            <p>{snapshot.browser_ipv6.includes(rule.id)
              ? "Đang dùng IPv4 và IPv6 qua proxy."
              : "Đang dùng IPv4 qua proxy vì chưa xác minh được IPv6. Trang chỉ hỗ trợ IPv6 sẽ không mở được."}</p>
            <BrowserCheck key={key(selected) + rule.proxy_id} />
          </>}
        </>}
      </div>
    </div>
  </section>;
}

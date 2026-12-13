import React, { useRef, useState } from "react";
import type { Config, LocalProxy } from "./types";

export function BotProxies({ config, running, busy, locked, edit, remove, toggle }: {
  config: Config;
  running: string[];
  busy: boolean;
  locked: boolean;
  edit: (value: LocalProxy) => void;
  remove: (id: string) => void;
  toggle: (id: string, active: boolean) => void;
}) {
  return <>
    <div className="notice inline">
      Chrome vẫn do bot mở và giữ nguyên profile, cookie, đăng nhập. Tạo cổng,
      bật cổng rồi thêm đoạn cấu hình bên dưới vào bot một lần. Giữ RouteLab
      chạy trong lúc dùng bot. Không cần extension hoặc quyền Administrator.
    </div>
    <div className="table-wrap">
      <table>
        <thead><tr><th>Bot / profile</th><th>Địa chỉ cho bot</th><th>Proxy đầu ra</th><th>Trạng thái</th><th>Thao tác</th></tr></thead>
        <tbody>{config.local_proxies.map(local => {
          const active = running.includes(local.id);
          return <React.Fragment key={local.id}>
            <tr>
              <td><b>{local.name}</b></td>
              <td><code>socks5://127.0.0.1:{local.port}</code></td>
              <td>{config.proxies.find(p => p.id === local.proxy_id)?.name ?? "—"}</td>
              <td><span className={"status " + (active ? "active" : "")}>{active ? "Đang bật" : "Đã tắt"}</span></td>
              <td><div className="actions">
                <button className={active ? "" : "primary"} disabled={busy} onClick={() => toggle(local.id, active)}>{active ? "Tắt cổng" : "Bật cổng"}</button>
                <button disabled={busy || locked} onClick={() => edit(local)}>Sửa / Đổi proxy</button>
                <button disabled={busy || locked || active} onClick={() => remove(local.id)}>Xóa</button>
              </div></td>
            </tr>
            <tr><td colSpan={5} className="bot-instructions">
              <details>
                <summary>Cấu hình Playwright cho {local.name}</summary>
                <p>Trong <code>browser.py</code>, thêm sau khối <code>launch_kwargs = &#123;...&#125;</code>, trước khi gọi <code>launch_persistent_context</code>:</p>
                <CopyCode port={local.port} />
                <p>Giữ nguyên <code>user_data_dir</code> của bot. Mỗi profile cần một cổng riêng. Khi đổi proxy, các kết nối cũ sẽ ngắt; chạy lại bot để tạo phiên kết nối mới.</p>
                <p>Kiểm tra IP bằng cách mở <code>https://api.ipify.org</code> trong Chrome của bot. Cổng chỉ nhận kết nối từ máy này qua SOCKS5 TCP, không cần username/password cục bộ.</p>
              </details>
            </td></tr>
          </React.Fragment>;
        })}</tbody>
      </table>
    </div>
    {!config.local_proxies.length && <div className="empty">
      <div>⇥</div><b>Chưa có proxy cho bot</b>
      <p>Thêm proxy đầu ra trong Danh sách proxy, rồi tạo cổng cho từng bot/profile.</p>
      <p>Ví dụ: selenium_chrome_profile → socks5://127.0.0.1:10801</p>
    </div>}
    <p className="bot-note">Cổng được lưu nhưng không tự bật khi mở lại RouteLab. Nếu proxy đầu ra có mật khẩu, nhập lại mật khẩu rồi bật cổng.</p>
  </>;
}

function CopyCode({ port }: { port: number }) {
  const text = `launch_kwargs["proxy"] = {\n    "server": "socks5://127.0.0.1:${port}"\n}`;
  const field = useRef<HTMLTextAreaElement>(null);
  const [message, setMessage] = useState("");
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setMessage("Đã sao chép");
    } catch {
      field.current?.focus();
      field.current?.select();
      setMessage("Đã chọn đoạn cấu hình; nhấn Ctrl+C để sao chép");
    }
  }
  return <div className="copy-code">
    <textarea ref={field} aria-label="Cấu hình proxy Playwright" readOnly rows={3} value={text} />
    <div className="actions"><button onClick={() => void copy()}>Sao chép cấu hình</button><small role="status">{message}</small></div>
  </div>;
}

export function BotProxyFields({ value, running, proxies, onChange }: {
  value: LocalProxy;
  running: boolean;
  proxies: Config["proxies"];
  onChange: (value: LocalProxy) => void;
}) {
  return <>
    <label>Tên bot / profile
      <input required value={value.name} placeholder="selenium_chrome_profile" onChange={e => onChange({ ...value, name: e.target.value })} />
    </label>
    <label>Cổng cục bộ (127.0.0.1)
      <input required type="number" min={1} max={65535} step={1} disabled={running} value={value.port} onChange={e => onChange({ ...value, port: Number(e.target.value) })} />
    </label>
    <small>{running ? "Tắt cổng trước khi đổi số cổng. Bạn vẫn có thể đổi proxy đầu ra." : "Dùng một số cổng khác nhau cho mỗi bot, ví dụ 10801, 10802."}</small>
    <label>Proxy đầu ra
      <select required value={value.proxy_id} onChange={e => onChange({ ...value, proxy_id: e.target.value })}>
        <option value="">Chọn proxy</option>
        {proxies.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
      </select>
    </label>
    {running && <p className="notice">Đổi proxy sẽ ngắt kết nối đang đi qua cổng này. Chạy lại bot sau khi lưu để kết nối bằng proxy mới.</p>}
  </>;
}

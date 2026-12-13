import React, { useEffect, useState } from "react";
import { api } from "./api";
import type { UpdateStatus } from "./types";

export function Updater({ active }: { active: boolean }) {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [error, setError] = useState("");
  const [working, setWorking] = useState(false);
  useEffect(() => {
    let mounted = true;
    const poll = async () => {
      try {
        const next = await api.updateStatus();
        if (mounted) setStatus(next);
      } catch (e) { if (mounted) setError(String(e)); }
    };
    void poll();
    const timer = window.setInterval(poll, 1500);
    return () => { mounted = false; window.clearInterval(timer); };
  }, []);
  async function check() {
    setWorking(true); setError("");
    try { setStatus(await api.checkUpdates()); }
    catch (e) { setError(String(e)); }
    finally { setWorking(false); }
  }
  async function install() {
    if (!window.confirm("Cài bản cập nhật và khởi động lại RouteLab? Sau khi mở lại, cần nhập lại mật khẩu proxy và bật lại các cổng.")) return;
    setWorking(true); setError("");
    try { await api.installUpdate(); }
    catch (e) { setError(String(e)); }
    finally { setWorking(false); }
  }
  const downloading = status?.phase === "downloading";
  const ready = status?.phase === "ready";
  const processing = working || status?.phase === "checking" || downloading || status?.phase === "installing";
  const label = !status ? "Đang kết nối…" : ({
    idle: "Sẽ tự kiểm tra và tải bản mới từ GitHub.",
    checking: "Đang kiểm tra GitHub Releases…",
    downloading: `Đang tải bản ${status.version} trong nền…`,
    ready: `Bản ${status.version} đã tải xong và xác minh chữ ký.`,
    installing: "Đang cài đặt và khởi động lại…",
    up_to_date: "Bạn đang dùng bản mới nhất.",
    error: "Chưa kiểm tra/tải được bản cập nhật.",
  })[status.phase];
  return <section className="update-panel" aria-label="Cập nhật ứng dụng">
    <div><b>Cập nhật RouteLab {status?.current_version ? `v${status.current_version}` : ""}</b>
      <p role="status">{label}</p>
      {downloading && <>
        <progress aria-label="Tiến độ tải cập nhật" value={status.downloaded} max={status.total ?? Math.max(status.downloaded + 1, 1)} />
        <small>{(status.downloaded / 1048576).toFixed(1)} MB{status.total ? ` / ${(status.total / 1048576).toFixed(1)} MB` : ""}</small>
      </>}
      {ready && active && <p>Dừng các cổng proxy, browser profile và engine để cài. Bản mới đã tải sẽ được giữ trong lúc bot đang chạy.</p>}
      {(error || status?.error) && <p role="alert" className="update-error">{error || status?.error}</p>}
      {status?.notes && <details><summary>Nội dung bản {status.version}</summary><p className="release-notes">{status.notes}</p></details>}
      <small>Tự kiểm tra khi mở app và mỗi 6 giờ, kể cả khi chạy nền. Chỉ khởi động lại khi bạn chọn cài.</small>
    </div>
    <div className="actions">
      {ready ? <button className="primary" disabled={active || processing} onClick={() => void install()}>Cập nhật và mở lại</button>
        : <button disabled={!status || processing} onClick={() => void check()}>Kiểm tra cập nhật</button>}
    </div>
  </section>;
}

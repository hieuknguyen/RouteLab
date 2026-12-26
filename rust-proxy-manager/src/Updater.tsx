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
    idle: "",
    checking: "Đang kiểm tra…",
    downloading: `Đang tải v${status.version}…`,
    ready: `Bản v${status.version} đã sẵn sàng.`,
    installing: "Đang cài đặt…",
    up_to_date: "Đã cập nhật",
    error: "Lỗi cập nhật",
  })[status.phase];
  return <section className="update-panel" aria-label="Cập nhật ứng dụng">
    <div className="update-version" role="status">
      <span>Windows{status?.current_version && ` · v${status.current_version}`}</span>
      <span>{label}</span>
    </div>
      {downloading && <>
        <progress aria-label="Tiến độ tải cập nhật" value={status.downloaded} max={status.total ?? Math.max(status.downloaded + 1, 1)} />
        <small>{(status.downloaded / 1048576).toFixed(1)} MB{status.total ? ` / ${(status.total / 1048576).toFixed(1)} MB` : ""}</small>
      </>}
      {ready && active && <p>Dừng các cổng proxy, profile và engine trước khi cài.</p>}
      {(error || status?.error) && <p role="alert" className="update-error">{error || status?.error}</p>}
      {status?.notes && <details><summary>Nội dung bản {status.version}</summary><p className="release-notes">{status.notes}</p></details>}
      {ready ? <button className="primary" disabled={active || processing} onClick={() => void install()}>Cập nhật và mở lại</button>
        : !downloading && status?.phase !== "installing" && <button disabled={!status || processing} onClick={() => void check()}>Kiểm tra cập nhật</button>}
  </section>;
}

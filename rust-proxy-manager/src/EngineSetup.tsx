import type { EngineSetupStatus } from "./types";

export const engineSetupActive = (status: EngineSetupStatus | null) => !!status && ["checking", "downloading", "verifying", "installing"].includes(status.phase);

export function EngineSetup({ status, disabled, install }: {
  status: EngineSetupStatus | null;
  disabled: boolean;
  install: () => void;
}) {
  const active = engineSetupActive(status);
  const environment = status?.environment;
  const restart = status?.phase === "restart_required";
  const unsupported = !!environment && !environment.supported;
  const reuse = !!environment?.installed_path && environment.driver_installed;
  return <section className="engine-setup" aria-label="Cài engine tự động">
    <div className="panel-heading">
      <div><h2>Engine tự động</h2><p>RouteLab tự chuẩn bị engine khi mở app: dùng bản đã có hoặc tải ProxiFyre {status?.version ?? "2.10.0"}, cài thành phần còn thiếu và lưu đường dẫn.</p></div>
      <button className="primary" disabled={disabled || active || restart || unsupported || !status} onClick={install}>
        {active ? "Đang chuẩn bị…" : restart ? "Cần khởi động lại Windows" : status?.phase === "ready" ? "Kiểm tra lại engine" : status?.phase === "error" ? "Thử lại ngay" : reuse ? "Chuẩn bị lại engine" : "Kiểm tra lại"}
      </button>
    </div>
    <p>Ứng dụng mặc định yêu cầu quyền Administrator khi mở; chấp nhận UAC của Windows để tiếp tục. Không cần chọn thư mục hay sửa file cấu hình. Nếu Windows yêu cầu khởi động lại, RouteLab tự tiếp tục khi bạn mở app sau đó.</p>
    <div className="engine-checks">
      <span>.NET Framework: {environment ? environment.framework_ready ? "Đã có" : "Cần 4.7.2 trở lên" : "Đang kiểm tra…"}</span>
      <span>Driver: {environment ? environment.driver_installed ? "Đã có" : "Chưa có" : "Đang kiểm tra…"}</span>
      <span>ProxiFyre: {environment ? environment.installed_path ? "Đã có" : "Chưa có đầy đủ" : "Đang kiểm tra…"}</span>
    </div>
    {unsupported && <p role="alert">Cài tự động hiện hỗ trợ Windows x64 trên CPU Intel/AMD.</p>}
    {environment && !environment.framework_ready && <p role="alert">Cài .NET Framework 4.7.2 trở lên qua Windows Update trước khi tiếp tục.</p>}
    {environment?.external_engine_running && <p>RouteLab sẽ tự chuyển giao engine đang chạy khi bạn áp dụng proxy, rồi khôi phục khi dừng.</p>}
    {(environment?.config_exists || environment?.service_conflict) && <p>Đã nhận diện bản ProxiFyre có sẵn. Cấu hình cũ được sao lưu tự động trước khi định tuyến và khôi phục khi dừng.</p>}
    <p role="status" className={status?.phase === "ready" ? "engine-success" : ""}>{status?.message ?? "Đang kiểm tra trạng thái engine…"}</p>
    {active && <><progress max={status?.total || 1} value={status?.phase === "checking" ? undefined : status?.downloaded} aria-label="Tiến độ tải engine" />
      {status?.phase === "downloading" && <small>{((status.downloaded / status.total) * 100).toFixed(0)}% · {(status.downloaded / 1048576).toFixed(1)} / {(status.total / 1048576).toFixed(1)} MB</small>}
      <p>Giữ RouteLab chạy trong lúc cài. Có thể bấm X để ẩn xuống khay hệ thống.</p></>}
    {status?.error && <p className="engine-error" role="alert">{status.error}</p>}
    {status?.log_path && <details><summary>Log cài đặt</summary><p className="path">{status.log_path}</p></details>}
    {disabled && !active && <small>Dừng engine, Browser profiles và Proxy cho bot trước khi cài.</small>}
  </section>;
}

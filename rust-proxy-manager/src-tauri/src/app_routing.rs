use crate::{
    applications::{routeable, same_executable},
    model::{Config, Rule},
};
use uuid::Uuid;

// Rules intentionally target the verified executable, not a PID. ProxiFyre does
// not support per-PID matching; all instances of this executable share the rule.
pub fn plan(config: &Config, executable: &str, proxy_id: Uuid) -> Result<(Config, Uuid), String> {
    if !std::path::Path::new(executable).is_absolute() || !routeable(executable) {
        return Err("Không thể định tuyến ứng dụng đã chọn".into());
    }
    config.proxy(proxy_id)?.validate()?;
    config.proxy(proxy_id)?.require_secret()?;
    let mut candidate = config.clone();
    let id = if let Some(rule) = candidate
        .rules
        .iter_mut()
        .find(|r| same_executable(&r.executable, executable))
    {
        rule.proxy_id = proxy_id;
        rule.enabled = true;
        rule.udp = false;
        rule.id
    } else {
        let id = Uuid::new_v4();
        candidate.rules.push(Rule {
            id,
            executable: executable.into(),
            proxy_id,
            enabled: true,
            udp: false,
        });
        id
    };
    candidate.validate()?;
    Ok((candidate, id))
}

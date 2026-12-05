//! Hook Profile (`minimal` | `standard` | `strict`) & Built-In Quality-Gate Hook CLI (`zenko hooks`).

use super::*;
use zenko_core::{
    HookProfile, HookProfileStatus, HookProfileUpdateRequest, IPC_METHOD_HOOKS_STATUS,
    IPC_METHOD_HOOKS_UPDATE,
};

fn print_hook_status(status: &HookProfileStatus) {
    let env_note = match status.env_profile_override {
        Some(ov) => format!(" (ZENKO_HOOK_PROFILE={})", ov.as_str()),
        None => String::new(),
    };
    println!(
        "Zenko Hook Profile: {} [configured={}]{}",
        status.effective_profile.as_str().to_uppercase(),
        status.configured_profile.as_str(),
        env_note
    );
    println!("  Built-In Native Rust Quality-Gate Hooks:");
    for h in &status.builtin_hooks {
        let state = match (h.active, h.disabled) {
            (true, _) => "ACTIVE  ",
            (false, true) => "DISABLED",
            (false, false) => "INACTIVE",
        };
        let mode = match h.blocking {
            true => "blocking",
            false => "advisory",
        };
        println!(
            "    [{state}] {:<32} ({:<11} · {}+ · {})",
            h.id,
            h.event,
            h.min_profile.as_str(),
            mode
        );
        println!("               {}", h.description);
    }
    println!("  Custom shell hooks configured: {}", status.custom_hooks_count);
    if !status.disabled_hooks.is_empty() {
        println!("  Disabled in config: {}", status.disabled_hooks.join(", "));
    }
    if !status.env_disabled_hooks.is_empty() {
        println!(
            "  Disabled via ZENKO_DISABLED_HOOKS: {}",
            status.env_disabled_hooks.join(", ")
        );
    }
}

pub async fn run_hooks_status(config_path: &Path, json_out: bool) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let status: HookProfileStatus = match ipc_call(&cfg, IPC_METHOD_HOOKS_STATUS, json!({})).await {
        Ok(resp) => {
            let val = unwrap_ipc_result(resp)?;
            serde_json::from_value(val).context("invalid hooks status from daemon")?
        }
        Err(_) => zenko_runtime::build_hook_profile_status(&cfg),
    };
    if json_out {
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        print_hook_status(&status);
    }
    Ok(())
}

pub async fn run_hooks_update(
    config_path: &Path,
    profile: Option<String>,
    enable_hook: Option<String>,
    disable_hook: Option<String>,
    json_out: bool,
) -> Result<()> {
    let parsed_profile = match profile.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match HookProfile::parse_loose(raw) {
            Some(p) => Some(p),
            None => anyhow::bail!(
                "invalid hook profile `{raw}` (expected: minimal | standard | strict)"
            ),
        },
        None => None,
    };

    let req = HookProfileUpdateRequest {
        profile: parsed_profile,
        disabled_hooks: None,
        enable_hook,
        disable_hook,
    };

    let mut cfg = ZenkoConfig::load_or_default(config_path)?;
    let status: HookProfileStatus =
        match ipc_call(&cfg, IPC_METHOD_HOOKS_UPDATE, serde_json::to_value(&req)?).await {
            Ok(resp) => {
                let val = unwrap_ipc_result(resp)?;
                serde_json::from_value(val).context("invalid hooks update response")?
            }
            Err(_) => {
                if let Some(p) = req.profile {
                    cfg.policy.hook_profile = p;
                }
                if let Some(ref id) = req.disable_hook {
                    let norm = id.trim().to_ascii_lowercase();
                    if !norm.is_empty()
                        && !cfg
                            .policy
                            .disabled_hooks
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&norm))
                    {
                        cfg.policy.disabled_hooks.push(norm);
                    }
                }
                if let Some(ref id) = req.enable_hook {
                    let norm = id.trim().to_ascii_lowercase();
                    cfg.policy
                        .disabled_hooks
                        .retain(|x| !x.eq_ignore_ascii_case(&norm));
                }
                cfg.save(config_path)?;
                zenko_runtime::build_hook_profile_status(&cfg)
            }
        };

    if json_out {
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        print_hook_status(&status);
    }
    Ok(())
}

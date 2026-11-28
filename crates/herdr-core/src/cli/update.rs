//! `hc update`: swap this hc for another build, keep the terminals running.

use super::*;

/// What a binary says it is (`hc 0.2.0`), if it is a working hc.
pub(super) fn version_of(path: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new(path).arg("--version").stdin(std::process::Stdio::null()).output().ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && v.starts_with("hc ")).then_some(v)
}

/// A release name for `--version`: `0.1.4` (it goes into a URL).
pub(super) fn release_version(s: &str) -> Result<String, String> {
    let parts: Vec<&str> = s.split('.').collect();
    let number = |p: &&str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if parts.len() == 3 && parts.iter().all(number) {
        Ok(s.into())
    } else {
        Err(format!("expected a release like 0.1.4, got {s:?}"))
    }
}

/// `hc 0.1.9` is older than `hc 0.2.0`; anything unparsed is not older.
pub(super) fn older(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u64>> {
        v.strip_prefix("hc ")?.split(['.', '-']).take(3).map(|p| p.parse().ok()).collect()
    };
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a < b)
}

/// The installed binary can be current while a core started before it was
/// replaced is still running. Do not start a core just to check its version.
pub(super) fn up_to_date(paths: &Paths, release: &str, human: String) -> Result<Out, RpcError> {
    let this = format!("hc {}", env!("CARGO_PKG_VERSION"));
    let mut out = Out { json: json!({"release": release, "now": this, "updated": false}), human };
    if let Some(stream) = client::connect_existing(paths) {
        let status = client::call(&stream, "server.status", json!({}))?;
        if older(&format!("hc {}", status["version"].as_str().unwrap_or_default()), &this) {
            client::call(&stream, "server.restart", json!({}))?;
            wait_closed(&stream);
            let status = call(paths, "server.status", json!({}))?;
            out.json["restarted"] = true.into();
            out.json["pid"] = status["pid"].clone();
            out.human.push_str(&format!("; older core restarted (pid {}), terminals kept", status["pid"]));
        }
    }
    restart_others(paths, &this, &mut out);
    Ok(out)
}

/// Every other session's core beside this one (`<session>.sock` in the same
/// folder) that runs an older hc restarts too, so they all run this binary.
/// Terminals are kept. What each did is what was observed afterwards.
fn restart_others(paths: &Paths, this: &str, out: &mut Out) {
    let Some(dir) = paths.socket.parent() else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut others = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(session) = name.strip_suffix(".sock") else { continue };
        if path == paths.socket || session.contains(".holder") {
            continue;
        }
        let Ok(stream) = crate::platform::connect(&path) else { continue };
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok();
        let Ok(status) = client::call(&stream, "server.status", json!({})) else { continue };
        let was = format!("hc {}", status["version"].as_str().unwrap_or_default());
        if !older(&was, this) {
            continue;
        }
        if client::call(&stream, "server.restart", json!({})).is_err() {
            others.push(json!({"session": session, "was": was, "restarted": false}));
            continue;
        }
        wait_closed(&stream);
        // Back when it answers again; a core that isn't is reported, never started from here.
        let back = (0..50).find_map(|_| {
            let stream = crate::platform::connect(&path).ok();
            let status = stream.and_then(|s| client::call(&s, "server.status", json!({})).ok());
            if status.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            status
        });
        let now = back.as_ref().map(|s| format!("hc {}", s["version"].as_str().unwrap_or_default()));
        out.human.push_str(&match &now {
            Some(now) => format!("; {session}: {was} -> {now}, terminals kept"),
            None => format!("; {session}: restarted from {was}, not answering yet"),
        });
        others.push(json!({"session": session, "was": was, "now": now, "restarted": true}));
    }
    if !others.is_empty() {
        out.json["others"] = others.into();
    }
}

/// Swaps the binary this hc runs from for `from`, then restarts the core
/// the planned way: every terminal keeps running. One swap path, for people
/// and for apps that bundle hc.
pub(super) fn update(paths: &Paths, from: &std::path::Path, force: bool) -> Result<Out, RpcError> {
    let source = crate::platform::update_source(from);
    let from = source.as_path();
    let refused = |why: String, hint: &str| RpcError::new("refused", why, hint);
    let dest = std::env::current_exe().and_then(|e| e.canonicalize()).map_err(|e| RpcError::internal(e.to_string()))?;
    let shown = dest.display().to_string();
    if let Some(manager) = client::installed_by() {
        let how = match manager {
            "homebrew" => "brew upgrade herdr-core",
            "nix" => "update it in your Nix configuration",
            "mise" => "mise upgrade herdr-core",
            _ => {
                return Err(refused(
                    format!("{} isn't writable by you", dest.parent().unwrap().display()),
                    "update herdr-core the way it was installed (package manager, or sudo)",
                ));
            }
        };
        return Err(refused(format!("{shown} belongs to {manager}"), how));
    }
    let was = format!("hc {}", env!("CARGO_PKG_VERSION"));
    let now = version_of(from).ok_or_else(|| refused(format!("{} is not a working hc", from.display()), ""))?;
    if older(&now, &was) && !force {
        return Err(refused(format!("{now} is older than this {was}"), "--force to go back anyway"));
    }
    // Staged beside it, checked, then swapped in: never a half-written hc.
    crate::platform::swap_in(from, &dest, |staged| version_of(staged).as_deref() == Some(now.as_str())).map_err(
        |e| match (e.kind(), crate::platform::bundle_update_hint()) {
            (std::io::ErrorKind::InvalidData, _) => refused(format!("the copy of {} does not run", from.display()), ""),
            (std::io::ErrorKind::InvalidInput, Some(hint)) => refused(e.to_string(), hint),
            _ => RpcError::internal(format!("cannot replace {shown}: {e}")),
        },
    )?;
    let restarted = match client::connect_existing(paths) {
        Some(stream) => {
            client::call(&stream, "server.restart", json!({}))?;
            wait_closed(&stream);
            true
        }
        None => false,
    };
    let status = call(paths, "server.status", json!({}))?;
    let human = format!(
        "{shown}: {was} -> {now}; core running again (pid {}), terminals kept{}",
        status["pid"],
        crate::platform::privacy_upgrade_notice(&dest)
    );
    let mut out = Out {
        json: json!({"path": shown, "was": was, "now": now, "restarted": restarted, "pid": status["pid"]}),
        human,
    };
    restart_others(paths, &now, &mut out);
    Ok(out)
}

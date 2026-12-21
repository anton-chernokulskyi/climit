use climit::PRODUCTS;
use serde_json::Value as V;
use tauri::{image::Image, tray::TrayIcon};

#[derive(Default, Debug)]
pub(super) struct Reading {
    pub percent: Option<f64>,
    pub level: u8,
    pub title: String,
    pub tooltip: String,
}

fn label(p: Option<f64>) -> String {
    p.map(climit::usage_percent).unwrap_or("—".into())
}

fn windows(s: &V) -> impl Iterator<Item = (&str, &V)> {
    [("Weekly", &s["week"]), ("5h", &s["five_hour"])]
        .into_iter()
        .chain(
            s["models"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| (m["name"].as_str().unwrap_or("Model"), m)),
        )
}

fn severity(signal: &V) -> u8 {
    match signal.as_str() {
        Some("stop" | "pacestop") => 2,
        Some("warn" | "pace" | "handoff") => 1,
        _ => 0,
    }
}

// Notify on new window transitions, even if another window remains at its limit.
pub(super) fn notification(s: &V, old: &V) -> Option<String> {
    if s["state"] == "paused" || s["alert"] == "stale" {
        return None;
    }
    let mut changes = vec![];
    for (name, w) in windows(s) {
        let signal = &w["signal"];
        if signal.is_null() || windows(old).any(|(n, prev)| n == name && prev["signal"] == *signal)
        {
            continue;
        }
        let message = match signal.as_str() {
            Some("stop") => "Stop threshold reached",
            Some("handoff") => "Handoff threshold reached",
            Some("warn") => "Near limit",
            _ => continue,
        };
        changes.push(format!("{} · {message}", clean(name)));
    }
    if s["alert"] != old["alert"] {
        match s["alert"].as_str() {
            Some("pace") => changes.push("Usage is ahead of your weekly pace".into()),
            Some("pacestop") => changes.push("Usage pacing threshold reached".into()),
            Some("handoff") if s["trigger"] == "daily" => {
                changes.push("Daily handoff threshold reached".into())
            }
            _ => (),
        }
    }
    (!changes.is_empty()).then(|| changes.join("\n"))
}

fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(28).collect()
}

// The most used window is independent of the most urgent policy decision.
// In particular, a five-hour handoff does not imply a weekly stop.
pub(super) fn reading(data: &V, mode: &str) -> Reading {
    let mut res = Reading::default();
    let mut tips = vec![];
    let mut labels = vec![];
    for (name, display) in PRODUCTS.into_iter().zip(["Claude", "Codex", "Antigravity"]) {
        let product = &data[name];
        if product["detected"] != true || (PRODUCTS.contains(&mode) && name != mode) {
            continue;
        }
        let mut peak = None;
        let mut lines = vec![];
        let mut level = 0;
        let hooked = product["installed"]["hook"] == true;
        let active = hooked && product["settings"]["enabled"] == true;
        let pools = product["groups"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(product));
        for s in pools {
            if s["alert"] == "stale" || s["state"] == "stale" {
                continue;
            }
            level = level.max(severity(&s["state"]));
            let mut parts = vec![];
            for (kind, window) in windows(s) {
                if let Some(p) = window["used_percentage"]
                    .as_f64()
                    .filter(|v| (0.0..=100.).contains(v))
                {
                    if peak.is_none_or(|old| p > old) {
                        peak = Some(p);
                    }
                    level = level.max(severity(&window["signal"]));
                    let pool = match kind {
                        "Weekly" => "weekly",
                        "5h" => "five_hour",
                        model => model,
                    };
                    let due = hooked
                        && s["blocked"] != true
                        && s["handoffs"]
                            .as_array()
                            .is_some_and(|items| items.iter().any(|h| h["pool"] == pool));
                    let status = match window["signal"].as_str() {
                        Some("stop") if active => " (stop)",
                        Some("stop") if due => " (stop threshold, handoff)",
                        Some("stop") => " (stop threshold)",
                        Some("handoff") if due => " (handoff)",
                        Some("handoff") => " (handoff threshold)",
                        Some("warn") => " (near limit)",
                        _ => "",
                    };
                    parts.push(format!("{} {}{status}", clean(kind), label(Some(p))));
                }
            }
            if !parts.is_empty() {
                match s["state"].as_str() {
                    Some("paused") => parts.push("paused".into()),
                    Some("pace") => parts.push("ahead of pace".into()),
                    Some("pacestop") if active => parts.push("pacing stop".into()),
                    Some("pacestop") => parts.push("pace threshold".into()),
                    _ => (),
                }
                let pool = match s["id"].as_str() {
                    Some("gemini") => "Gemini".into(),
                    Some("3p") => "Claude / GPT".into(),
                    _ => s["name"].as_str().map(clean).unwrap_or_default(),
                };
                if !pool.is_empty() {
                    parts.insert(0, pool);
                }
                lines.push(parts.join(" · "));
            }
        }
        let text = label(peak);
        if lines.is_empty() {
            tips.push(format!("{display} —"));
        } else {
            tips.push(format!("{display}   {}", lines.join("\n    ")));
        }
        labels.push(text);
        res.level = res.level.max(level);
        if peak > res.percent {
            res.percent = peak
        }
    }
    res.tooltip = if tips.is_empty() {
        "Climit".into()
    } else {
        tips.join("\n")
    };
    if let Some(name) = data["wsl"].as_str() {
        res.tooltip = format!(
            "WSL · {}\n{}",
            name.chars().take(32).collect::<String>(),
            res.tooltip
        );
    }
    // Windows reserves 128 UTF-16 units including the terminating NUL.
    if cfg!(windows) && res.tooltip.encode_utf16().count() > 127 {
        res.tooltip = res
            .tooltip
            .replace("Weekly ", "W ")
            .replace(" · ", " ")
            .replace(" (stop threshold)", " [limit]")
            .replace(" (handoff threshold)", " [handoff limit]")
            .replace(" (near limit)", " [warn]")
            .replace("   ", " ");
    }
    if cfg!(windows) && res.tooltip.encode_utf16().count() > 127 {
        let mut units = 0;
        res.tooltip = res
            .tooltip
            .chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= 126
            })
            .collect();
        res.tooltip.push('…');
    }
    res.title = match mode {
        "icon" => String::new(),
        "both" if !labels.is_empty() => labels.join(" · "),
        "remaining" => label(res.percent.map(|p| 100. - p)),
        _ => label(res.percent),
    };
    res
}

#[cfg(target_os = "macos")]
fn dark(tray: &TrayIcon) -> bool {
    use objc2_app_kit::NSAppearanceCustomization;
    tray.with_inner_tray_icon(|inner| {
        let button = inner
            .ns_status_item()?
            .button(objc2::MainThreadMarker::new()?)?;
        Some(
            button
                .effectiveAppearance()
                .name()
                .to_string()
                .contains("Dark"),
        )
    })
    .ok()
    .flatten()
    .unwrap_or(false)
}
#[cfg(windows)]
fn dark(_: &TrayIcon) -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
        .unwrap_or(0)
        == 0
}
#[cfg(not(any(windows, target_os = "macos")))]
fn dark(_: &TrayIcon) -> bool {
    false
}

pub(super) fn apply(tray: &TrayIcon, r: Reading) {
    if cfg!(target_os = "macos") && r.level == 0 {
        let _ = tray.set_icon_templated(Some(icon(r.percent, 0, false)));
    } else {
        let _ = tray.set_icon(Some(icon(r.percent, r.level, dark(tray))));
    }
    // Tauri passes the bitmap to AppKit at 1x. Keep the 2x raster at 18 points.
    #[cfg(target_os = "macos")]
    let _ = tray.with_inner_tray_icon(move |inner| {
        use objc2_app_kit::NSAccessibility;
        let button = inner
            .ns_status_item()?
            .button(objc2::MainThreadMarker::new()?)?;
        button.setAccessibilityLabel(Some(&objc2_foundation::NSString::from_str(&r.tooltip)));
        let image = button.image()?;
        let mut size = image.size();
        size.width = 18.;
        size.height = 18.;
        image.setSize(size);
        Some(())
    });
    #[cfg(not(target_os = "macos"))]
    let _ = tray.set_tooltip(Some(&r.tooltip));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(Some(r.title));
}

// B2: a transparent 16-unit glyph. Two ticks survive downsampling.
// Rasterize rounded strokes with a one-pixel antialias fringe.
pub(super) fn icon(used: Option<f64>, level: u8, dark: bool) -> Image<'static> {
    let side = if cfg!(windows) { 32 } else { 36 };
    let scale = side as f64 / 16.;
    let ink = if dark { [247, 248, 251] } else { [24, 27, 32] };
    let accent = match (level, dark) {
        (2, true) => [255, 116, 111],
        (2, false) => [220, 48, 47],
        (1, true) => [255, 189, 73],
        (1, false) => [197, 116, 0],
        _ => ink,
    };
    let p = used.unwrap_or(0.);
    let mut data = Vec::with_capacity(side * side * 4);
    for j in 0..side {
        for i in 0..side {
            let x = (i as f64 + 0.5) / scale - 7.5;
            let y = (j as f64 + 0.5) / scale - 8.;
            let angle = y.atan2(x).to_degrees().rem_euclid(360.);
            let opacity = |d: f64, r: f64| ((r - d) * scale + 0.5).clamp(0., 1.);
            let arc = |lo: f64, hi: f64| {
                let a = angle.clamp(lo, hi).to_radians();
                opacity((x - 5.9 * a.cos()).hypot(y - 5.9 * a.sin()), 0.775)
            };
            let mut alpha = 0f64;
            for (lo, hi, start, len) in [(39., 214., 0., 66.), (291., 321., 88., 12.)] {
                alpha = alpha.max(arc(lo, hi) * 0.3);
                if p > start {
                    alpha = alpha.max(arc(lo, lo + (hi - lo) * ((p - start) / len).min(1.)))
                }
            }
            for (a, start) in [(241f64, 68.), (265., 78.)] {
                let (s, c) = a.to_radians().sin_cos();
                let r = (x * c + y * s).clamp(4.72, 7.08);
                alpha = alpha.max(
                    opacity((x - r * c).hypot(y - r * s), 0.57)
                        * (0.3 + 0.7 * ((p - start) / 8.).clamp(0., 1.)),
                )
            }
            let bar = opacity((x - x.clamp(1.5, 7.15)).hypot(y), 0.7);
            data.extend(if bar > 0. { accent } else { ink });
            data.push((255. * alpha.max(if used.is_some() { bar } else { bar * 0.3 })) as u8)
        }
    }
    Image::new_owned(data, side as u32, side as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn model_signals_include_the_source_without_rounding_up() {
        let old = json!({"week":{"used_percentage":89.6,"signal":"handoff"},"state":"handoff"});
        let mut s = old.clone();
        s["detected"] = json!(true);
        s["models"] = json!([{"name":"Fable","used_percentage":99.99,"signal":"stop"}]);
        let r = reading(&json!({"claude":s}), "max");
        assert_eq!((r.level, r.title.as_str()), (2, "99.9%"));
        assert!(r
            .tooltip
            .contains("Weekly 89.6% (handoff threshold) · Fable 99.9% (stop threshold)"));
        assert_eq!(
            notification(&s, &old).as_deref(),
            Some("Fable · Stop threshold reached")
        );
        assert_eq!(notification(&s, &s), None);
    }
    #[test]
    fn handoff_tooltip_follows_hook_decisions() {
        let mut data = json!({"claude":{"detected":true,"installed":{"hook":true},"settings":{"enabled":true},"blocked":true,"handoffs":[],"five_hour":{"used_percentage":97,"signal":"handoff"}}});
        assert!(reading(&data, "max")
            .tooltip
            .contains("(handoff threshold)"));
        data["claude"]["blocked"] = json!(false);
        data["claude"]["settings"]["enabled"] = json!(false);
        data["claude"]["handoffs"] = json!([{"pool":"five_hour"}]);
        assert!(reading(&data, "max").tooltip.contains("(handoff)"));
    }
    #[test]
    fn compares_every_live_window_without_inventing_a_stop() {
        let mut v = json!({"claude":{"detected":true,"week":{"used_percentage":55},"five_hour":{"used_percentage":92},"state":"handoff"},"codex":{"detected":true,"week":{"used_percentage":99},"alert":"stale","state":"paused"}});
        let r = reading(&v, "max");
        assert_eq!((r.title.as_str(), r.level), ("92%", 1));
        assert!(r.tooltip.contains("5h"));
        assert_eq!(reading(&v, "remaining").title, "8%");
        assert_eq!(reading(&v, "codex").percent, None);
        v["claude"]["models"] = json!([{"name":"Opus","used_percentage":94}]);
        assert_eq!(reading(&v, "max").percent, Some(94.));
        v["antigravity"] = json!({"detected":true,"groups":[{"state":"stop","week":{"used_percentage":90}},{"name":"Gemini","five_hour":{"used_percentage":97}},{"state":"stale","week":{"used_percentage":100}}]});
        let r = reading(&v, "both");
        assert_eq!(r.title, "94% · — · 97%");
        assert_eq!((r.percent, r.level), (Some(97.), 2));
        assert_eq!(reading(&v, "claude").level, 1);
        assert!(reading(&v, "icon").title.is_empty());
    }
    #[test]
    fn only_the_bar_changes_color() {
        let normal = icon(Some(90.), 0, false);
        let red = icon(Some(90.), 2, false);
        let mut changed = 0;
        for (i, (a, b)) in normal
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(red.rgba().as_chunks::<4>().0.iter())
            .enumerate()
        {
            if a != b {
                changed += 1;
                assert!(i % normal.width() as usize >= normal.width() as usize / 2);
                assert_eq!(a[3], b[3])
            }
        }
        assert!(changed > 0);
        assert_ne!(icon(None, 0, false).rgba(), icon(Some(0.), 0, false).rgba())
    }
}

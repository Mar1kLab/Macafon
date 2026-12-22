//! The OLED screen saver by hand: `cargo run -p macafon-backend-windows --example screensaver --
//! <idle seconds> <run seconds> [--manual]`. Prints every status change.
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use macafon_backend_windows::{displays, screensaver};
    use std::time::{Duration, Instant};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let seconds = |index: usize, default| {
        args.get(index)
            .and_then(|value| value.parse().ok())
            .map_or(Duration::from_secs(default), Duration::from_secs)
    };
    let monitors = displays::monitors()?
        .into_iter()
        .filter_map(|monitor| {
            let layout = monitor.layout.filter(|l| l.mirror_of.is_none())?;
            println!("{} at {}, {}", monitor.name, layout.x, layout.y);
            Some(screensaver::Monitor {
                id: monitor.identity.path,
                x: layout.x,
                y: layout.y,
                selected: true,
            })
        })
        .collect();
    let started = Instant::now();
    let saver = screensaver::Screensaver::spawn(
        screensaver::Settings {
            enabled: true,
            idle_timeout: seconds(0, 5),
            check_interval: Duration::from_millis(250),
            pixel_shift_px: 0,
            detect_media: true,
            per_monitor_media: true,
            block_on_muted: false,
            per_monitor_input: false,
            debug: false,
            monitors,
        },
        move |status| println!("{:.2?} {status:?}", started.elapsed()),
    )?;
    if args.iter().any(|arg| arg == "--manual") {
        saver.start();
    }
    std::thread::sleep(seconds(1, 20));
    Ok(())
}

#[cfg(not(windows))]
fn main() {}

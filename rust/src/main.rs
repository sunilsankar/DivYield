#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    // Mirrors desktop.py: --port 0 picks a free port, a fixed port is used for the Vite dev proxy.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut port = 0u16;
    let mut server_only = false;
    let mut worker_once = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--port" => {
                port = args
                    .get(index + 1)
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(0);
                index += 2;
            }
            "--server-only" => {
                server_only = true;
                index += 1;
            }
            "--worker-once" => {
                worker_once = true;
                index += 1;
            }
            _ => index += 1,
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    if worker_once {
        // Headless single sync run, used by the Windows scheduled task.
        let state = divyield::build_state(&divyield::config::db_path())?;
        let result = rt.block_on(divyield::services::combined_sync::run_combined_sync(
            &state.db,
            &state.sync_state,
            "AUTO",
        ));
        eprintln!("DivYield worker finished: {}", result);
        return Ok(());
    }

    let (listener, router, state) = rt.block_on(divyield::bind(port))?;
    let bound_port = listener.local_addr()?.port();
    divyield::log_info!("DivYield API listening on http://127.0.0.1:{bound_port}");

    rt.spawn(async move {
        divyield::services::scheduler::spawn_scheduler(state.clone());
        if let Err(err) = axum::serve(listener, router).await {
            divyield::log_error!("server error: {err}");
        }
    });

    if server_only {
        // Headless mode for the parity harness and CI.
        rt.block_on(async { std::future::pending::<()>().await });
        return Ok(());
    }

    tauri::Builder::default()
        .setup(move |app| {
            let url = tauri::Url::parse(&format!("http://127.0.0.1:{bound_port}"))?;
            tauri::WebviewWindowBuilder::new(
                app.handle(),
                "main",
                tauri::WebviewUrl::External(url),
            )
            .title("DivYield")
            .inner_size(1280.0, 800.0)
            .min_inner_size(900.0, 600.0)
            .maximized(true)
            .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|err| -> Box<dyn Error> { Box::new(err) })
}

extern crate cb_simulation;
use cb_simulation::kay::TypedID;

#[macro_use]
extern crate rust_embed_flag;

extern crate ctrlc;

const VERSION: &str = include_str!("../.version");
// Storage layout changed: never open old mmap saves with the new actor schema.
const SAVE_VERSION: &str = "citybound-save-schema-12-mobility-grade-separated";

mod init;
mod browser_ui_server;
mod save_guard;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn main() {
    let (network_config, city_folder, run_for_seconds, managed_stdin) = init::match_cmd_line_args(VERSION);
    let guard = match save_guard::SaveGuard::acquire(std::path::Path::new(&city_folder), SAVE_VERSION) {
        Ok(guard) => guard,
        Err(error) => { eprintln!("City not opened: {}", error); std::process::exit(2); }
    };

    init::print_start_message(VERSION, &network_config);

    let running = Arc::new(AtomicBool::new(true));
    let running_2 = running.clone();

    ctrlc::set_handler(move || {
        running_2.store(false, Ordering::SeqCst);
        println!("Stopping Citybound safely...");
    })
    .expect("Error setting Ctrl-C handler");

    // Opt-in launcher protocol. EOF also stops a managed server cleanly if the
    // parent process disappears; ordinary console launches keep Ctrl-C behavior.
    if managed_stdin {
        let managed_running = running.clone();
        ::std::thread::spawn(move || {
            use std::io::{BufRead, stdin};
            let input = stdin();
            let mut reader = input.lock();
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.trim() == "stop" => break,
                    Ok(_) => {}
                }
            }
            managed_running.store(false, Ordering::SeqCst);
        });
    }

    let network_config_2 = network_config.clone();
    ::std::thread::spawn(move || {
        browser_ui_server::start_browser_ui_server(VERSION, network_config_2);
    });

    init::ensure_crossplatform_proper_thread(move || {
        let savegame_exists = guard.exists;
        println!("{} city {}...", if savegame_exists { "Loading" } else { "Creating" }, city_folder);

        let mut system = Box::new(cb_simulation::kay::ActorSystem::new_mmap_persisted(
            cb_simulation::kay::Networking::new(
                0,
                vec![network_config.bind_sim.clone(), "ws-client".to_owned()],
                network_config.batch_msg_bytes,
                network_config.ok_turn_dist,
                network_config.skip_ratio,
            ),
            &city_folder,
            cb_simulation::kay::Tuning::default()
        ));
        init::set_error_hook();

        cb_simulation::setup_common(&mut system);
        if savegame_exists {
            if let Err(actor_type) = system.validate_compact_state() {
                eprintln!("City not opened: saved actor state is not compact ({}). Preserve the files and restore a verified clean backup.", actor_type);
                std::process::exit(2);
            }
        }
        system.networking_connect();

        let world = &mut system.world();

        let time = if savegame_exists {
            cb_simulation::cb_time::actors::TimeID::global_first(world)
        } else {
            cb_simulation::spawn_for_server(world)
        };
        system.process_all_messages();
        if system.panic_happened { panic!("City initialization failed"); }
        guard.initialized(SAVE_VERSION).expect("Could not write savegame version");
        println!("Simulation running. Press Ctrl-C for clean shutdown.");
        let started = std::time::Instant::now();

        let mut frame_counter = init::FrameCounter::new();
        let mut skip_turns = 0;

        while running.load(Ordering::SeqCst) && !system.panic_happened && run_for_seconds.map_or(true, |seconds| started.elapsed() < std::time::Duration::from_secs(seconds)) {
            frame_counter.start_frame();

            system.process_all_messages();

            if skip_turns == 0 {
                time.progress(world);
                system.process_all_messages();
            }

            system.networking_send_and_receive();
            system.process_all_messages();

            if skip_turns > 0 {
                skip_turns -= 1;
            } else {
                let maybe_should_skip = system.networking_finish_turn();
                if let Some(should_skip) = maybe_should_skip {
                    skip_turns = should_skip.min(100);
                }
            }

            frame_counter.sleep_if_faster_than(120);
        }
        if system.panic_happened { panic!("Simulation failed; city marked unclean."); }
        drop(system);
        guard.finish().expect("Could not mark clean shutdown");
        println!("City closed cleanly.");
    });
}

//! Lists this computer's event subscriptions and their status (needs administrator rights
//! and the Windows Event Collector service): `cargo run -p evtcore --example subscriptions`.

use evtcore::subscriptions;

fn main() {
    println!("Windows Event Collector: {:?}", subscriptions::service_state());
    match subscriptions::list() {
        Err(e) => println!("Subscriptions could not be listed: {e} ({})", e.0),
        Ok(names) => {
            for name in names {
                println!("{name}");
                match subscriptions::read(&name) {
                    Ok(s) => println!("  {s:?}"),
                    Err(e) => println!("  settings: {e}"),
                }
                match subscriptions::status(&name) {
                    Ok(s) => println!("  {s:?}"),
                    Err(e) => println!("  status: {e}"),
                }
            }
        }
    }
}

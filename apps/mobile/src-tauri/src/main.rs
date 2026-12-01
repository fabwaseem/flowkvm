// Desktop entry, for trying the app on a computer while developing (phones use the library).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    flowkvm_remote_lib::run()
}

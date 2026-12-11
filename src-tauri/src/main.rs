// Windows release derlemesinde ek konsol penceresini engeller.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    eko_studio_lib::run()
}

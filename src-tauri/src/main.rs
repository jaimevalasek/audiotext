// Desktop launches must never allocate a console, including local debug builds.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    aioson_audiotext_lib::run()
}

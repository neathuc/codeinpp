pub mod actions;
pub mod font_dialog;
pub mod icons;
pub mod schemes;
pub mod settings;
pub mod theme;
pub mod theme_dialog;
pub mod window;

use gtk4::prelude::*;

pub const APP_ID: &str = "dev.codeinpp.IDE";

/// Starts the GTK4 application event loop with dark theme defaults and bundled assets.
pub fn run() -> gtk4::glib::ExitCode {
    let app = gtk4::Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(|application| {
        if let Some(gtk_settings) = gtk4::Settings::default() {
            gtk_settings.set_gtk_application_prefer_dark_theme(true);
        }
        schemes::install_and_register_schemes();
        icons::install_and_register_icons();
        gtk4::Window::set_default_icon_name(icons::APP_ICON_NAME);
        window::build_main_window(application);
    });

    app.run()
}

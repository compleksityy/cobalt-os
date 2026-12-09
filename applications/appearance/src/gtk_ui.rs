//! The GTK 4 and libadwaita window for Appearance.
//!
//! This module only builds rows and connects them to the model in `lib.rs`.
//! Every change writes through [`AppearanceApp::set`], which saves the settings
//! file; the running session watches that file, so the panel and dock update
//! while this window is still open.
//!
//! The window follows the Cobalt OS design language: a dark graphite backdrop
//! from the theme tokens and one accent colour for selection and focus.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::{AppearanceApp, Control, Value};

const APPLICATION_ID: &str = "org.cmplx.Appearance";

/// Start the application. Returns the exit code of the GTK run loop.
pub fn run(app: AppearanceApp) -> std::process::ExitCode {
    let application = adw::Application::builder()
        .application_id(APPLICATION_ID)
        .build();
    let state = Rc::new(RefCell::new(app));
    application.connect_activate(move |application| {
        build_window(application, &state);
    });
    // The command line was already handled in `main`, so GTK gets no arguments.
    if application.run_with_args::<&str>(&[]) == glib::ExitCode::SUCCESS {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

fn build_window(application: &adw::Application, state: &Rc<RefCell<AppearanceApp>>) {
    let window = adw::ApplicationWindow::builder()
        .application(application)
        .title("Appearance")
        .default_width(880)
        .default_height(780)
        .build();

    apply_window_theme(&window, state);

    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new("Appearance", "Look, layout and motion");
    header.set_title_widget(Some(&title));

    let status = gtk::Label::new(Some("Changes are saved at once"));
    status.add_css_class("dim-label");
    status.set_margin_end(12);
    header.pack_end(&status);

    let page = adw::PreferencesPage::new();
    let sections: Vec<(String, String, Vec<Control>)> = {
        let app = state.borrow();
        app.model()
            .sections()
            .iter()
            .map(|section| {
                (
                    section.title.to_string(),
                    section.description.to_string(),
                    section.controls.clone(),
                )
            })
            .collect()
    };

    for (section_title, description, controls) in sections {
        let group = adw::PreferencesGroup::builder()
            .title(section_title)
            .description(description)
            .build();
        for control in controls {
            group.add(&row_for(&control, state, &status));
        }
        page.add(&group);
    }

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    window.set_content(Some(&toolbar));
    window.present();
}

fn row_for(
    control: &Control,
    state: &Rc<RefCell<AppearanceApp>>,
    status: &gtk::Label,
) -> gtk::Widget {
    match control {
        Control::Toggle {
            id,
            title,
            subtitle,
            value,
        } => {
            let row = adw::SwitchRow::builder()
                .title(title)
                .subtitle(subtitle)
                .build();
            row.set_active(*value);
            let id = id.clone();
            let state = state.clone();
            let status = status.clone();
            row.connect_active_notify(move |row| {
                apply(&state, &id, Value::Toggle(row.is_active()), &status);
            });
            row.upcast()
        }
        Control::Number {
            id,
            title,
            subtitle,
            min,
            max,
            step,
            value,
        } => {
            let row = adw::ActionRow::builder()
                .title(title)
                .subtitle(subtitle)
                .build();
            let scale = gtk::Scale::with_range(
                gtk::Orientation::Horizontal,
                f64::from(*min),
                f64::from(*max),
                f64::from(*step),
            );
            scale.set_value(f64::from(*value));
            scale.set_draw_value(true);
            scale.set_digits(2);
            scale.set_size_request(240, -1);
            scale.set_valign(gtk::Align::Center);
            row.add_suffix(&scale);
            let id = id.clone();
            let state = state.clone();
            let status = status.clone();
            scale.connect_value_changed(move |scale| {
                apply(&state, &id, Value::Number(scale.value() as f32), &status);
            });
            row.upcast()
        }
        Control::Choice {
            id,
            title,
            subtitle,
            options,
            selected,
        } => {
            let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
            let list = gtk::StringList::new(&labels);
            let row = adw::ComboRow::builder()
                .title(title)
                .subtitle(subtitle)
                .build();
            row.set_model(Some(&list));
            if let Some(index) = options.iter().position(|o| &o.id == selected) {
                row.set_selected(index as u32);
            }
            let ids: Vec<String> = options.iter().map(|o| o.id.clone()).collect();
            let id = id.clone();
            let state = state.clone();
            let status = status.clone();
            row.connect_selected_notify(move |row| {
                if let Some(choice) = ids.get(row.selected() as usize) {
                    apply(&state, &id, Value::Choice(choice.clone()), &status);
                }
            });
            row.upcast()
        }
        Control::Text {
            id,
            title,
            subtitle,
            value,
        } => {
            let row = adw::EntryRow::new();
            row.set_title(title);
            row.set_tooltip_text(Some(subtitle));
            row.set_text(value);
            let id = id.clone();
            let state = state.clone();
            let status = status.clone();
            // A text row commits with Enter, so half-typed colours are never
            // written to the settings file.
            row.connect_apply(move |row| {
                apply(&state, &id, Value::Text(row.text().to_string()), &status);
            });
            row.upcast()
        }
    }
}

/// Send one change to the model and report the result in the header bar.
fn apply(state: &Rc<RefCell<AppearanceApp>>, id: &str, value: Value, status: &gtk::Label) {
    let mut app = state.borrow_mut();
    match app.set(id, value) {
        Ok(true) => {
            status.set_text("Saved");
            match id {
                "type.interface" => apply_interface_font(&mut app),
                "type.mono" => apply_monospace_font(&mut app),
                _ => {}
            }
        }
        Ok(false) => {}
        Err(error) => status.set_text(&error),
    }
}

/// Apply the chosen interface font to this process at once, so the window shows
/// the result. Other applications read the same value from the settings file.
fn apply_interface_font(app: &mut AppearanceApp) {
    let family = app
        .model()
        .settings()
        .appearance
        .typography
        .ui_family
        .clone();
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_font_name(Some(&format!("{family} 11")));
    }
}

fn apply_monospace_font(app: &mut AppearanceApp) {
    let family = app
        .model()
        .settings()
        .appearance
        .typography
        .mono_family
        .clone();
    if let Some(settings) = gtk::Settings::default() {
        // GTK 4.16 added the monospace font setting. Older GTK has no property
        // for it, and setting a property that does not exist would panic, so the
        // property is looked up first.
        if settings.find_property("gtk-monospace-font-name").is_some() {
            settings.set_property("gtk-monospace-font-name", format!("{family} 11"));
        }
    }
}

/// Put the window on the Cobalt OS palette: dark graphite surfaces.
fn apply_window_theme(window: &adw::ApplicationWindow, state: &Rc<RefCell<AppearanceApp>>) {
    let theme = state.borrow().model().settings().theme(true);
    let accent = theme.palette.accent;
    let style = adw::StyleManager::default();
    match state.borrow().model().settings().appearance.mode {
        system_theme::ThemeMode::Light => style.set_color_scheme(adw::ColorScheme::ForceLight),
        system_theme::ThemeMode::Dark => style.set_color_scheme(adw::ColorScheme::ForceDark),
        system_theme::ThemeMode::Auto => style.set_color_scheme(adw::ColorScheme::Default),
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&format!(
        "window, .background {{ background-color: #{bg}; color: #{fg}; }}\n\
         .accent {{ color: #{accent}; }}\n\
         .dim-label {{ color: #{muted}; }}\n\
         row:selected {{ background-color: #{sel}; }}",
        bg = hex(theme.palette.background),
        fg = hex(theme.palette.text),
        accent = hex(accent),
        muted = hex(theme.palette.text_secondary),
        sel = hex(theme.palette.elevated),
    ));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    window.add_css_class("cobalt-appearance");
}

fn hex(colour: system_theme::Rgba) -> String {
    format!("{:02x}{:02x}{:02x}", colour.r, colour.g, colour.b)
}

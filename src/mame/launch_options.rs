//! Turns what was set for a game into options for MAME.
//!
//! An option is given only when it differs from what MAME does by itself, so
//! that `mame.ini` still counts for everything the user left alone here. A few
//! are always given, since OxMameUI's first values are not MAME's.

use crate::models::game_properties::{
    AdvancedProperties, BGFXSettings, DisplayProperties, GameProperties, MiscProperties,
    OSDOptions, Resolution, RotationMode, SDLDriverOptions, ScreenProperties, ScreenSelection,
    SoundProperties, VideoMode, ViewSelection,
};
use std::path::Path;

/// The options for `properties`, without the game and the folders.
pub fn launch_options(properties: &GameProperties) -> Vec<String> {
    let first = GameProperties::default();
    let mut options = Options(Vec::new());
    options.add_window(&properties.display);
    options.add_picture(properties, &first);
    match properties.display.video_mode {
        VideoMode::OpenGL => options.add_opengl(&properties.advanced),
        VideoMode::BGFX => {
            options.add_bgfx(
                &properties.advanced.bgfx_settings,
                &first.advanced.bgfx_settings,
            );
        }
        _ => {}
    }
    options.add_speed(&properties.screen, &first.screen);
    options.add_sound(&properties.sound, &first.sound);
    options.add_machine(&properties.miscellaneous, &first.miscellaneous);
    options.add_controls(&properties.miscellaneous, &first.miscellaneous);
    options.add_screens(&properties.miscellaneous);
    options.add_records(&properties.miscellaneous, &first.miscellaneous);
    options.add_sdl(&properties.sdl_options);
    options.add_devices(&properties.osd_options, &first.osd_options);
    options.0
}

/// What keeps games at full speed on slow computers: frames are left out only
/// when needed, and the graphics card scales the picture. It leaves alone what
/// the user chose.
pub fn automatic_performance(properties: &GameProperties) -> Vec<String> {
    let mut options = Options(Vec::new());
    options.on(!properties.screen.auto_frameskip, "autoframeskip");
    if properties.screen.frameskip_value == 0 {
        options.set("frameskip", 3);
    }
    if properties.display.video_mode == VideoMode::Auto {
        options.set("video", VideoMode::OpenGL.as_arg());
    }
    options.0
}

/// The name MAME wants for a GLSL shader: the path without the ending. Nothing
/// when one of its two files is not there.
pub(crate) fn glsl_shader_base(path: &str) -> Option<&str> {
    let endings = [".vsh", ".fsh"];
    let base = endings
        .iter()
        .find_map(|ending| path.strip_suffix(ending))
        .unwrap_or(path);
    let complete = endings
        .iter()
        .all(|ending| Path::new(&format!("{base}{ending}")).is_file());
    (complete && !base.is_empty()).then_some(base)
}

struct Options(Vec<String>);

impl Options {
    /// Give an option without a value if it is `wanted`.
    fn on(&mut self, wanted: bool, name: &str) {
        if wanted {
            self.0.push(format!("-{name}"));
        }
    }

    /// Switch an option on or off, whatever MAME would do by itself.
    fn switch(&mut self, on: bool, name: &str) {
        self.0
            .push(format!("-{}{name}", if on { "" } else { "no" }));
    }

    fn set(&mut self, name: &str, value: impl ToString) {
        self.0.extend([format!("-{name}"), value.to_string()]);
    }

    /// Give a value unless it is the first one or empty.
    fn differs<T: PartialEq + ToString>(&mut self, name: &str, value: &T, first: &T) {
        let text = value.to_string();
        if value != first && !text.is_empty() {
            self.set(name, text);
        }
    }

    /// Give a number with two digits if they differ from those of `first`.
    fn differs_visibly(&mut self, name: &str, value: f32, first: f32) {
        self.differs(name, &format!("{value:.2}"), &format!("{first:.2}"));
    }

    fn text(&mut self, name: &str, value: &Option<String>) {
        if let Some(value) = value.as_ref().filter(|value| !value.is_empty()) {
            self.set(name, value);
        }
    }

    /// Give one of MAME's modules, unless it is to choose itself.
    fn module(&mut self, name: &str, module: &str) {
        if !matches!(module, "" | "auto") {
            self.set(name, module);
        }
    }

    fn add_window(&mut self, display: &DisplayProperties) {
        self.on(display.run_in_window, "window");
        self.on(!display.start_out_maximized, "nomaximize");
        self.switch(display.enforce_aspect_ratio, "keepaspect");
        self.module("video", display.video_mode.as_arg());
        self.on(!display.throttle, "nothrottle");

        // Which ways the picture may be stretched by parts of a pixel.
        let DisplayProperties {
            stretch_only_x_axis: only_x,
            stretch_only_y_axis: only_y,
            ..
        } = *display;
        if display.auto_select_stretch_axis {
            self.on(true, "autostretchxy");
        } else {
            let one_way = display.use_non_integer_scaling && only_x != only_y;
            self.on(
                one_way || !display.use_non_integer_scaling,
                "nounevenstretch",
            );
            self.on(one_way && only_x, "unevenstretchx");
            self.on(one_way && only_y, "unevenstretchy");
        }
        self.on(display.overscan_on_targets, "intoverscan");
        self.differs("intscalex", &display.horizontal_scale_factor, &0);
        self.differs("intscaley", &display.vertical_scale_factor, &0);
    }

    fn add_picture(&mut self, properties: &GameProperties, first: &GameProperties) {
        let (display, usual) = (&properties.display, &first.display);
        for (name, value, first) in [
            ("gamma", display.gamma_correction, usual.gamma_correction),
            (
                "brightness",
                display.brightness_correction,
                usual.brightness_correction,
            ),
            (
                "contrast",
                display.contrast_correction,
                usual.contrast_correction,
            ),
            (
                "pause_brightness",
                display.pause_brightness,
                usual.pause_brightness,
            ),
        ] {
            self.differs_visibly(name, value, first);
        }
        if display.bitmap_prescaling > 1 {
            self.set("prescale", display.bitmap_prescaling);
        }
        let effect = properties.screen.effect.clone();
        self.text("effect", &effect.filter(|effect| effect != "none"));
        let misc = &properties.miscellaneous;
        self.on(misc.bilinear || display.use_bilinear_filtering, "filter");
        self.on(misc.burnin, "burnin");
        let draws_in_pause = misc.update_pause || display.update_main_window_during_pause;
        self.on(draws_in_pause, "update_in_pause");

        // Half a turn is the picture flipped both ways.
        let half_turn = display.rotation == RotationMode::Rotate180;
        self.0.extend(
            Some(display.rotation.as_arg())
                .filter(|turn| !turn.is_empty())
                .map(str::to_owned),
        );
        self.on(display.flip_screen_upside_down != half_turn, "flipy");
        self.on(display.flip_screen_left_right != half_turn, "flipx");
        self.on(display.auto_rotate_right, "autoror");
        self.on(display.auto_rotate_left, "autorol");
    }

    fn add_opengl(&mut self, opengl: &AdvancedProperties) {
        self.on(opengl.force_power_of_two_textures, "gl_forcepow2texture");
        self.on(opengl.dont_use_gl_arb_texture_rectangle, "gl_notexturerect");
        self.on(!opengl.enable_vbo, "nogl_vbo");
        self.on(!opengl.enable_pbo, "nogl_pbo");
        if !opengl.enable_glsl {
            return;
        }
        self.on(true, "gl_glsl");
        self.set("gl_glsl_filter", opengl.glsl_filter.as_arg());
        for (name, shaders) in [
            ("glsl_shader_mame", &opengl.glsl_shader_mame),
            ("glsl_shader_screen", &opengl.glsl_shader_screen),
        ] {
            // MAME has ten passes of each.
            for (pass, shader) in shaders.iter().take(10).enumerate() {
                if let Some(base) = glsl_shader_base(shader) {
                    self.set(&format!("{name}{pass}"), base);
                }
            }
        }
    }

    fn add_bgfx(&mut self, bgfx: &BGFXSettings, first: &BGFXSettings) {
        self.module("bgfx_backend", bgfx.backend.as_arg());
        self.differs(
            "bgfx_screen_chains",
            &bgfx.screen_chains,
            &first.screen_chains,
        );
        self.on(bgfx.enable_debug, "bgfx_debug");
        self.text("bgfx_shadow_mask", &bgfx.shadow_mask);
        self.text("bgfx_lut", &bgfx.lut_texture);
        self.text("bgfx_path", &bgfx.bgfx_path);
        self.text("bgfx_avi_name", &bgfx.avi_name);
    }

    fn add_speed(&mut self, screen: &ScreenProperties, first: &ScreenProperties) {
        self.on(screen.wait_for_vertical_sync, "waitvsync");
        self.on(screen.sync_to_monitor_refresh, "syncrefresh");
        self.on(screen.refresh_speed, "refreshspeed");
        self.on(screen.low_latency, "lowlatency");
        self.on(screen.auto_frameskip, "autoframeskip");
        self.differs("frameskip", &screen.frameskip_value, &first.frameskip_value);
        self.switch(screen.sleep_when_idle, "sleep");
        self.differs_visibly("speed", screen.emulation_speed, first.emulation_speed);
        self.differs(
            "seconds_to_run",
            &screen.seconds_to_run,
            &first.seconds_to_run,
        );

        // Screens that are drawn with lines.
        self.differs(
            "beam_width_min",
            &screen.beam_width_min,
            &first.beam_width_min,
        );
        self.differs(
            "beam_width_max",
            &screen.beam_width_max,
            &first.beam_width_max,
        );
        self.differs("beam_dot_size", &screen.beam_dot_size, &first.beam_dot_size);
        self.differs(
            "beam_intensity_weight",
            &screen.beam_intensity_weight,
            &first.beam_intensity_weight,
        );
        self.differs("flicker", &screen.flicker, &first.flicker);
    }

    fn add_sound(&mut self, sound: &SoundProperties, first: &SoundProperties) {
        self.module("sound", sound.sound_mode.as_arg());
        if sound.audio_latency > 0.0 {
            self.set("audio_latency", format!("{:.1}", sound.audio_latency));
        }
        self.switch(sound.use_samples, "samples");
        self.differs("samplerate", &sound.sample_rate, &first.sample_rate);
        self.differs(
            "volume",
            &sound.volume_attenuation,
            &first.volume_attenuation,
        );
    }

    /// The machine itself and MAME's own menus.
    fn add_machine(&mut self, misc: &MiscProperties, first: &MiscProperties) {
        self.on(!misc.read_config, "noreadconfig");
        self.on(misc.write_config, "writeconfig");
        self.text("bios", &misc.bios);
        self.text("ramsize", &misc.ram_size);
        if misc.nvram_save != first.nvram_save {
            self.0.push(misc.nvram_save.as_arg().to_owned());
        }
        self.on(misc.cheat, "cheat");
        self.on(misc.skip, "skip_gameinfo");
        self.on(misc.confirm, "confirm_quit");
        self.differs("ui", &misc.ui_type.as_arg(), &first.ui_type.as_arg());
        self.text("uifont", &misc.ui_font);
        self.on(!misc.ui_mouse, "noui_mouse");
        self.text("language", &misc.language);
        self.on(!misc.plugins, "noplugins");
        self.text("plugin", &misc.plugin);
        self.text("noplugin", &misc.noplugin);
        self.text("autoboot_command", &misc.autoboot_command);
        self.differs(
            "autoboot_delay",
            &misc.autoboot_delay,
            &first.autoboot_delay,
        );
        self.text("autoboot_script", &misc.autoboot_script);
        if let Some(count) = misc.num_processors {
            self.set("numprocessors", count);
        }

        self.on(!misc.drc, "nodrc");
        self.on(misc.drc_c, "drc_use_c");
        self.on(misc.log_uml, "drc_log_uml");
        self.on(misc.log_native, "drc_log_native");
        self.on(misc.verbose, "verbose");
        self.on(misc.log, "log");
        self.on(misc.oslog, "oslog");
        self.on(misc.console, "console");
        self.on(misc.debug, "debug");
        self.on(misc.debuglog, "debuglog");
        self.text("debugscript", &misc.debug_script);
        self.differs("bench", &misc.bench, &first.bench);
    }

    fn add_controls(&mut self, misc: &MiscProperties, first: &MiscProperties) {
        self.on(misc.multi_keyboard, "multikeyboard");
        self.on(misc.multi_mouse, "multimouse");
        self.on(misc.steady_key, "steadykey");
        self.on(misc.ui_active, "ui_active");
        self.on(misc.natural, "natural");
        self.on(misc.contradictory, "joystick_contradictory");
        self.module("joystick_map", &misc.joystick_map);
        for (name, value, first) in [
            (
                "joystick_deadzone",
                misc.joystick_deadzone,
                first.joystick_deadzone,
            ),
            (
                "joystick_saturation",
                misc.joystick_saturation,
                first.joystick_saturation,
            ),
            (
                "joystick_threshold",
                misc.joystick_threshold,
                first.joystick_threshold,
            ),
        ] {
            self.differs(name, &value, &first);
        }
        self.differs("coin_impulse", &misc.coin_impulse, &first.coin_impulse);
        for (name, device, first) in [
            ("paddle", misc.paddle_device, first.paddle_device),
            ("adstick", misc.adstick_device, first.adstick_device),
            ("pedal", misc.pedal_device, first.pedal_device),
            ("dial", misc.dial_device, first.dial_device),
            ("trackball", misc.trackball_device, first.trackball_device),
            ("lightgun", misc.lightgun_device, first.lightgun_device),
            (
                "positional",
                misc.positional_device,
                first.positional_device,
            ),
            ("mouse", misc.mouse_device, first.mouse_device),
        ] {
            let name = format!("{name}_device");
            self.differs(&name, &device.as_arg(), &first.as_arg());
        }
    }

    fn add_screens(&mut self, misc: &MiscProperties) {
        if misc.num_screens > 1 {
            self.set("numscreens", misc.num_screens);
        }
        // The name of a screen says more than its number.
        match (misc.screen_name.as_str(), &misc.screen_number) {
            ("" | "auto", ScreenSelection::Screen(number)) => self.set("screen", number),
            ("" | "auto", ScreenSelection::Default) => {}
            (name, _) => self.set("screen", name),
        }
        if let Resolution::Custom(width, height) = misc.resolution {
            self.set("resolution", format!("{width}x{height}"));
        }
        self.on(
            misc.switchres || misc.switch_resolutions_to_fit,
            "switchres",
        );
        if !misc.autoselect_aspect {
            let (width, height) = misc.aspect_ratio;
            self.set("aspect", format!("{width}:{height}"));
        }
        if let ViewSelection::Custom(view) = &misc.view {
            self.set("view", view);
        }
        self.on(misc.crop, "artwork_crop");
        self.text("fallback_artwork", &misc.fallback_artwork);
        self.text("override_artwork", &misc.override_artwork);
    }

    /// Saved states, and games recorded and played again.
    fn add_records(&mut self, misc: &MiscProperties, first: &MiscProperties) {
        self.text("state", &misc.state_name);
        self.on(misc.auto_save, "autosave");
        self.on(misc.rewind, "rewind");
        self.differs(
            "rewind_capacity",
            &misc.rewind_capacity,
            &first.rewind_capacity,
        );
        self.text("record", &misc.record_file);
        self.text("playback", &misc.playback_file);
        self.on(misc.exit_after, "exit_after_playback");
    }

    fn add_sdl(&mut self, sdl: &SDLDriverOptions) {
        for (name, driver) in [
            ("videodriver", &sdl.video_driver),
            ("renderdriver", &sdl.render_driver),
            ("audiodriver", &sdl.audio_driver),
            ("gl_lib", &sdl.gl_lib),
        ] {
            self.module(name, driver.as_deref().unwrap_or_default());
        }
        self.on(sdl.show_video_fps, "sdlvideofps");
        self.on(sdl.center_horizontal, "centerh");
        self.on(sdl.center_vertical, "centerv");
        self.differs("scalemode", &sdl.scale_mode.as_arg(), &"none");
        self.on(sdl.use_all_heads, "useallheads");
        self.text("attach_window", &sdl.attach_window);
        if sdl.enable_keymap {
            self.on(true, "keymap");
            self.text("keymap_file", &sdl.keymap_file);
        }
        self.on(sdl.enable_touch, "enable_touch");
        self.on(sdl.sixaxis_support, "sixaxis");
        self.on(sdl.dual_lightgun, "dual_lightgun");
        for (number, gun) in (1..).zip(&sdl.lightgun_mappings) {
            self.differs(&format!("lightgun_index{number}"), gun, &String::new());
        }
    }

    fn add_devices(&mut self, osd: &OSDOptions, first: &OSDOptions) {
        for (name, module) in [
            ("keyboardprovider", osd.keyboard_provider.as_arg()),
            ("mouseprovider", osd.mouse_provider.as_arg()),
            ("lightgunprovider", osd.lightgun_provider.as_arg()),
            ("joystickprovider", osd.joystick_provider.as_arg()),
            ("uifontprovider", osd.ui_font_provider.as_arg()),
        ] {
            self.module(name, module);
        }
        self.set("output", osd.output_provider.as_arg());
        self.differs("midiprovider", &osd.midi_provider.as_arg(), &"none");
        self.differs("networkprovider", &osd.network_provider.as_arg(), &"none");
        self.differs(
            "monitorprovider",
            &osd.monitor_provider,
            &first.monitor_provider,
        );
        self.text("uimodekey", &osd.ui_mode_key);
        self.text("controller_map", &osd.controller_map_file);
        self.on(osd.background_input, "background_input");

        self.differs("debugger", &osd.debugger.as_arg(), &"none");
        self.differs("debugger_host", &osd.debugger_host, &first.debugger_host);
        self.differs("debugger_port", &osd.debugger_port, &first.debugger_port);
        self.text("debugger_font", &osd.debugger_font);
        self.differs(
            "debugger_font_size",
            &osd.debugger_font_size,
            &first.debugger_font_size,
        );
        self.differs("watchdog", &osd.watchdog, &first.watchdog);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::game_properties::{AutoInputDevice, DebuggerType, SoundMode};

    /// The options after `change`, without those that are always given.
    fn options(change: impl FnOnce(&mut GameProperties)) -> String {
        let mut properties = GameProperties::default();
        change(&mut properties);
        let usual = launch_options(&GameProperties::default());
        let mut given = launch_options(&properties);
        for option in &usual {
            if let Some(at) = given.iter().position(|given| given == option) {
                given.remove(at);
            }
        }
        given.join(" ")
    }

    #[test]
    fn without_changes_only_the_usual_options_are_given() {
        let usual = launch_options(&GameProperties::default()).join(" ");
        assert_eq!(usual, "-window -keepaspect -sleep -samples -output none");
    }

    #[test]
    fn a_change_gives_the_option_that_mame_knows() {
        for (given, expected) in [
            (options(|p| p.display.gamma_correction = 1.2), "-gamma 1.20"),
            (options(|p| p.display.gamma_correction = 1.001), ""),
            (
                options(|p| p.display.enforce_aspect_ratio = false),
                "-nokeepaspect",
            ),
            (
                options(|p| p.display.use_non_integer_scaling = false),
                "-nounevenstretch",
            ),
            (
                options(|p| p.display.stretch_only_x_axis = true),
                "-nounevenstretch -unevenstretchx",
            ),
            (
                options(|p| p.display.video_mode = VideoMode::Direct3D),
                "-video d3d",
            ),
            (
                options(|p| p.display.video_mode = VideoMode::Software),
                "-video soft",
            ),
            (
                options(|p| p.display.rotation = RotationMode::Rotate90),
                "-ror",
            ),
            (
                options(|p| p.display.rotation = RotationMode::Rotate180),
                "-flipy -flipx",
            ),
            (options(|p| p.screen.effect = Some("none".into())), ""),
            (options(|p| p.screen.flicker = 20), "-flicker 20"),
            (
                options(|p| p.sound.sound_mode = SoundMode::PulseAudio),
                "-sound pulse",
            ),
            (
                options(|p| p.sound.audio_latency = 1.5),
                "-audio_latency 1.5",
            ),
            (
                options(|p| p.miscellaneous.exit_after = true),
                "-exit_after_playback",
            ),
            (options(|p| p.miscellaneous.bilinear = true), "-filter"),
            (options(|p| p.miscellaneous.crop = true), "-artwork_crop"),
            (options(|p| p.miscellaneous.switchres = true), "-switchres"),
            (
                options(|p| p.miscellaneous.joystick_deadzone = 0.4),
                "-joystick_deadzone 0.4",
            ),
            (
                options(|p| p.miscellaneous.dial_device = AutoInputDevice::Mouse),
                "-dial_device mouse",
            ),
            (
                options(|p| p.osd_options.debugger = DebuggerType::GdbStub),
                "-debugger gdbstub",
            ),
            (options(|p| p.osd_options.debugger_host.clear()), ""),
            (
                options(|p| p.sdl_options.lightgun_mappings[1] = "a".into()),
                "-lightgun_index2 a",
            ),
        ] {
            assert_eq!(given, expected);
        }
    }

    #[test]
    fn a_half_turn_and_a_mirrored_picture_add_up() {
        let given = options(|p| {
            p.display.rotation = RotationMode::Rotate180;
            p.display.flip_screen_left_right = true;
        });
        assert_eq!(given, "-flipy");
    }

    #[test]
    fn the_name_of_a_screen_counts_more_than_its_number() {
        let numbered = |p: &mut GameProperties| {
            p.miscellaneous.screen_number = ScreenSelection::Screen(2);
        };
        assert_eq!(options(numbered), "-screen 2");
        let named = options(|p| {
            numbered(p);
            p.miscellaneous.screen_name = "lcd".into();
        });
        assert_eq!(named, "-screen lcd");
    }

    #[test]
    fn shaders_are_given_when_both_files_are_there() {
        let folder = tempfile::tempdir().unwrap();
        for file in ["crt.vsh", "crt.fsh", "half.vsh"] {
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        let crt = folder.path().join("crt").display().to_string();
        let given = options(|p| {
            p.display.video_mode = VideoMode::OpenGL;
            p.advanced.enable_glsl = true;
            p.advanced.glsl_shader_screen[0] = format!("{crt}.fsh");
            p.advanced.glsl_shader_screen[1] = crt.replace("crt", "half");
        });
        assert!(
            given.ends_with(&format!("-gl_glsl_filter 1 -glsl_shader_screen0 {crt}")),
            "{given}"
        );
        assert_eq!(glsl_shader_base(""), None);
    }

    #[test]
    fn automatic_performance_leaves_alone_what_was_chosen() {
        let mut properties = GameProperties::default();
        let all = automatic_performance(&properties).join(" ");
        assert_eq!(all, "-autoframeskip -frameskip 3 -video opengl");
        properties.screen.auto_frameskip = true;
        properties.screen.frameskip_value = 2;
        properties.display.video_mode = VideoMode::Software;
        assert!(automatic_performance(&properties).is_empty());
    }
}

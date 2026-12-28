//! What can be set for a game: the options that MAME gets when it starts.

use super::keyboard::default_keyboard_bindings;
use super::tables::{choices, settings};
use std::collections::BTreeMap;

settings! {
    /// All that can be set for one game, or for all that have nothing of their own.
    GameProperties {
        game_name: String = "Default Game".into(),
        display: DisplayProperties = Default::default(),
        advanced: AdvancedProperties = Default::default(),
        screen: ScreenProperties = Default::default(),
        sound: SoundProperties = Default::default(),
        miscellaneous: MiscProperties = Default::default(),
        sdl_options: SDLDriverOptions = Default::default(),
        osd_options: OSDOptions = Default::default(),
    }

    /// The window and the picture in it.
    DisplayProperties {
        run_in_window: bool = true,
        start_out_maximized: bool = true,
        enforce_aspect_ratio: bool = true,
        throttle: bool = true,
        bitmap_prescaling: u8 = 1,
        gamma_correction: f32 = 1.0,
        brightness_correction: f32 = 1.0,
        contrast_correction: f32 = 1.0,
        pause_brightness: f32 = 0.65,
        use_bilinear_filtering: bool = false,
        update_main_window_during_pause: bool = false,
        video_mode: VideoMode = VideoMode::Auto,
        rotation: RotationMode = RotationMode::Default,
        flip_screen_upside_down: bool = false,
        flip_screen_left_right: bool = false,
        use_non_integer_scaling: bool = true,
        stretch_only_x_axis: bool = false,
        stretch_only_y_axis: bool = false,
        auto_select_stretch_axis: bool = false,
        overscan_on_targets: bool = false,
        horizontal_scale_factor: u8 = 0,
        vertical_scale_factor: u8 = 0,
        auto_rotate_right: bool = false,
        auto_rotate_left: bool = false,
    }

    /// What the graphics card does with the picture.
    AdvancedProperties {
        enable_glsl: bool = false,
        glsl_filter: GLSLFilter = GLSLFilter::Bilinear,
        force_power_of_two_textures: bool = false,
        dont_use_gl_arb_texture_rectangle: bool = true,
        enable_vbo: bool = true,
        enable_pbo: bool = true,
        /// One for each pass; empty for none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        glsl_shader_mame: Vec<String> = vec![String::new(); 10],
        /// One for each pass; empty for none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        glsl_shader_screen: Vec<String> = vec![String::new(); 10],
        bgfx_settings: BGFXSettings = Default::default(),
    }

    /// MAME's BGFX output.
    BGFXSettings {
        screen_chains: String = "default".into(),
        backend: BGFXBackend = BGFXBackend::Auto,
        enable_debug: bool = false,
        shadow_mask: Option<String> = None,
        lut_texture: Option<String> = None,
        bgfx_path: Option<String> = None,
        avi_name: Option<String> = None,
    }

    /// Speed, frames and vector screens.
    ScreenProperties {
        triple_buffering: bool = false,
        sync_to_monitor_refresh: bool = false,
        wait_for_vertical_sync: bool = false,
        refresh_speed: bool = false,
        low_latency: bool = false,
        frame_skipping: FrameSkipping = Default::default(),
        emulation_speed: f32 = 1.0,
        effect: Option<String> = None,
        full_screen_gamma: f32 = 1.10,
        full_screen_brightness: f32 = 1.00,
        full_screen_contrast: f32 = 1.00,
        seconds_to_run: u32 = 0,
        auto_frameskip: bool = false,
        frameskip_value: u8 = 0,
        sleep_when_idle: bool = true,
        beam_width_min: f32 = 1.0,
        beam_width_max: f32 = 1.0,
        beam_dot_size: f32 = 1.0,
        beam_intensity_weight: f32 = 0.0,
        flicker: u32 = 0,
    }

    /// Kept for files saved by older versions.
    FrameSkipping {
        automatic: bool = false,
        draw_every_frame: u8 = 1,
    }

    /// Sound.
    SoundProperties {
        sound_mode: SoundMode = SoundMode::Auto,
        use_samples: bool = true,
        sample_rate: u32 = 48000,
        volume_attenuation: i8 = 0,
        audio_latency: f32 = 0.0,
    }

    /// Everything that fits in no other group.
    MiscProperties {
        num_screens: u8 = 1,
        screen_number: ScreenSelection = ScreenSelection::Default,
        resolution: Resolution = Resolution::Auto,
        view: ViewSelection = ViewSelection::Auto,
        autoselect_aspect: bool = true,
        aspect_ratio: (u8, u8) = (4, 3),
        switch_resolutions_to_fit: bool = false,
        custom_args: String = String::new(),
        num_processors: Option<u32> = None,
        write_config: bool = false,
        read_config: bool = true,
        auto_save: bool = false,
        rewind: bool = false,
        rewind_capacity: u32 = 100,
        state_name: Option<String> = None,
        playback_file: Option<String> = None,
        record_file: Option<String> = None,
        exit_after: bool = false,
        bilinear: bool = false,
        burnin: bool = false,
        crop: bool = false,
        fallback_artwork: Option<String> = None,
        override_artwork: Option<String> = None,
        multi_keyboard: bool = false,
        multi_mouse: bool = false,
        steady_key: bool = false,
        ui_active: bool = false,
        contradictory: bool = false,
        natural: bool = false,
        joystick_map: String = "auto".into(),
        joystick_deadzone: f32 = 0.3,
        joystick_saturation: f32 = 0.85,
        joystick_threshold: f32 = 0.3,
        coin_impulse: i32 = 0,
        /// The mouse aims in gun games, beside the arrow keys.
        aim_with_mouse: bool = true,
        paddle_device: AutoInputDevice = AutoInputDevice::Keyboard,
        adstick_device: AutoInputDevice = AutoInputDevice::Keyboard,
        pedal_device: AutoInputDevice = AutoInputDevice::Keyboard,
        dial_device: AutoInputDevice = AutoInputDevice::Keyboard,
        trackball_device: AutoInputDevice = AutoInputDevice::Keyboard,
        lightgun_device: AutoInputDevice = AutoInputDevice::Keyboard,
        positional_device: AutoInputDevice = AutoInputDevice::Keyboard,
        mouse_device: AutoInputDevice = AutoInputDevice::Mouse,
        verbose: bool = false,
        log: bool = false,
        oslog: bool = false,
        debug: bool = false,
        update_pause: bool = false,
        debuglog: bool = false,
        debug_script: Option<String> = None,
        drc: bool = true,
        drc_c: bool = false,
        log_uml: bool = false,
        log_native: bool = false,
        bios: Option<String> = None,
        ram_size: Option<String> = None,
        nvram_save: NvramSaveMode = NvramSaveMode::Save,
        cheat: bool = false,
        skip: bool = false,
        ui_font: Option<String> = None,
        ui_type: MameUiType = MameUiType::Simple,
        ui_mouse: bool = true,
        language: Option<String> = None,
        confirm: bool = false,
        console: bool = false,
        switchres: bool = false,
        autoboot_command: Option<String> = None,
        autoboot_delay: u32 = 0,
        autoboot_script: Option<String> = None,
        plugins: bool = true,
        plugin: Option<String> = None,
        noplugin: Option<String> = None,
        bench: u32 = 0,
        screen_name: String = "auto".into(),
    }

    /// The SDL library, which MAME uses on Linux.
    SDLDriverOptions {
        video_driver: Option<String> = None,
        render_driver: Option<String> = None,
        audio_driver: Option<String> = None,
        gl_lib: Option<String> = None,
        show_video_fps: bool = false,
        center_horizontal: bool = false,
        center_vertical: bool = false,
        scale_mode: SDLScaleMode = SDLScaleMode::None,
        use_all_heads: bool = false,
        attach_window: Option<String> = None,
        enable_keymap: bool = false,
        keymap_file: Option<String> = None,
        enable_touch: bool = false,
        sixaxis_support: bool = false,
        dual_lightgun: bool = false,
        /// One for each light gun; empty for none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        lightgun_mappings: Vec<String> = vec![String::new(); 8],
    }

    /// Input devices, output and debugging.
    OSDOptions {
        ui_mode_key: Option<String> = None,
        controller_map_file: Option<String> = None,
        background_input: bool = false,
        /// Whether MAME gets the keys below, in a file of its own.
        use_keyboard_bindings: bool = false,
        /// The key for each of MAME's input ports.
        keyboard_bindings: BTreeMap<String, String> = default_keyboard_bindings(),
        ui_font_provider: OSDProvider = OSDProvider::Auto,
        output_provider: OutputProvider = OutputProvider::None,
        keyboard_provider: OSDProvider = OSDProvider::Auto,
        mouse_provider: OSDProvider = OSDProvider::Auto,
        lightgun_provider: LightgunProvider = LightgunProvider::Auto,
        joystick_provider: JoystickProvider = JoystickProvider::Auto,
        debugger: DebuggerType = DebuggerType::None,
        debugger_host: String = "127.0.0.1".into(),
        debugger_port: u32 = 23946,
        debugger_font: Option<String> = None,
        debugger_font_size: u32 = 12,
        watchdog: u32 = 0,
        midi_provider: MidiProvider = MidiProvider::None,
        network_provider: NetworkProvider = NetworkProvider::None,
        monitor_provider: String = "sdl".into(),
    }
}

choices! {
    /// How MAME draws the picture.
    VideoMode {
        #[default]
        Auto = "auto", "Auto";
        OpenGL = "opengl", "OpenGL";
        Direct3D = "d3d", "Direct3D";
        Software = "soft", "Software";
        BGFX = "bgfx", "BGFX";
    }

    /// How the picture is turned. MAME has no word for a half turn: it is the
    /// picture flipped both ways.
    RotationMode {
        #[default]
        Default = "", "Default";
        Rotate0 = "-norotate", "0";
        Rotate90 = "-ror", "90";
        Rotate180 = "", "180";
        Rotate270 = "-rol", "270";
    }

    GLSLFilter {
        Plain = "0", "Plain";
        #[default]
        Bilinear = "1", "Bilinear";
        Bicubic = "2", "Bicubic";
    }

    /// What BGFX draws with.
    BGFXBackend {
        #[default]
        Auto = "auto", "Auto";
        D3D9 = "d3d9", "D3D9";
        D3D11 = "d3d11", "D3D11";
        D3D12 = "d3d12", "D3D12";
        OpenGL = "opengl", "OpenGL";
        Metal = "metal", "Metal";
        Vulkan = "vulkan", "Vulkan";
    }

    SoundMode {
        #[default]
        Auto = "auto", "Auto";
        SDL = "sdl", "SDL";
        PortAudio = "portaudio", "PortAudio";
        PulseAudio = "pulse", "PulseAudio";
        None = "none", "None";
    }

    /// The device that stands in for a control of the cabinet.
    AutoInputDevice {
        #[default]
        Keyboard = "keyboard", "Keyboard";
        Mouse = "mouse", "Mouse";
        Lightgun = "lightgun", "Lightgun";
        Joystick = "joystick", "Joystick";
        None = "none", "None";
    }

    /// Whether the memory that a machine keeps when it is off is saved.
    NvramSaveMode {
        None = "-nonvram_save", "Do not save";
        // MAME has no third way; older versions offered one.
        #[default]
        #[serde(alias = "Diff")]
        Save = "-nvram_save", "Save";
    }

    /// The look of MAME's own menus.
    MameUiType {
        #[default]
        Simple = "simple", "Simple";
        Cabinet = "cabinet", "Cabinet";
    }

    SDLScaleMode {
        #[default]
        None = "none", "None";
        HWBlit = "hwblit", "Hardware Blit";
        HWBest = "hwbest", "Hardware Best";
        YV12 = "yv12", "YV12";
        YUY2 = "yuy2", "YUY2";
        YV12x2 = "yv12x2", "YV12 x2";
        YUY2x2 = "yuy2x2", "YUY2 x2";
    }

    DebuggerType {
        #[default]
        None = "none", "None";
        Qt = "qt", "Qt";
        ImGui = "imgui", "ImGui";
        GdbStub = "gdbstub", "GDB Stub";
    }

    MidiProvider {
        PortMidi = "pm", "PortMIDI";
        #[default]
        None = "none", "None";
    }

    NetworkProvider {
        TapTun = "taptun", "TAP/TUN";
        #[default]
        None = "none", "None";
    }

    OSDProvider {
        #[default]
        Auto = "auto", "Auto";
        SDL = "sdl", "SDL";
        None = "none", "None";
    }

    /// Where MAME reports lamps and other outputs of the cabinet.
    OutputProvider {
        #[default]
        None = "none", "None";
        Console = "console", "Console";
        Network = "network", "Network";
    }

    LightgunProvider {
        #[default]
        Auto = "auto", "Auto";
        SDL = "sdl", "SDL";
        X11 = "x11", "X11";
        None = "none", "None";
    }

    JoystickProvider {
        #[default]
        Auto = "auto", "Auto";
        SDLGame = "sdlgame", "SDL Game";
        SDLJoy = "sdljoy", "SDL Joystick";
        None = "none", "None";
    }
}

/// The screen of the computer that a game appears on.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ScreenSelection {
    Default,
    Screen(u8),
}

/// Width and height of the screen while a game runs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Resolution {
    Auto,
    Custom(u32, u32),
}

/// The arrangement of artwork and screens, by the name MAME gives it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ViewSelection {
    Auto,
    Custom(String),
}

impl BGFXBackend {
    /// Those that exist on this system.
    pub fn available_backends() -> Vec<Self> {
        let exists = |backend: &Self| match backend {
            Self::Auto | Self::OpenGL => true,
            Self::D3D9 | Self::D3D11 | Self::D3D12 => cfg!(windows),
            Self::Vulkan => cfg!(any(windows, target_os = "linux")),
            Self::Metal => cfg!(target_os = "macos"),
        };
        Self::ALL.iter().copied().filter(exists).collect()
    }

    pub fn is_available(&self) -> bool {
        Self::available_backends().contains(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_little_in_it_gets_first_values_for_the_rest() {
        let saved = r#"{"game_name": "pacman", "sound": {"sample_rate": 8000}}"#;
        let read: GameProperties = serde_json::from_str(saved).unwrap();
        let mut expected = GameProperties {
            game_name: "pacman".to_owned(),
            ..GameProperties::default()
        };
        expected.sound.sample_rate = 8000;
        assert_eq!(read, expected);
    }

    #[test]
    fn what_is_saved_comes_back() {
        let mut properties = GameProperties::default();
        properties.display.video_mode = VideoMode::BGFX;
        properties.advanced.glsl_shader_mame[3] = "/shaders/crt".to_owned();
        properties.miscellaneous.resolution = Resolution::Custom(640, 480);
        properties.miscellaneous.view = ViewSelection::Custom("Cocktail".to_owned());
        properties.miscellaneous.nvram_save = NvramSaveMode::None;
        properties.osd_options.keyboard_bindings.clear();
        let json = serde_json::to_string(&properties).unwrap();
        assert_eq!(
            serde_json::from_str::<GameProperties>(&json).unwrap(),
            properties
        );
        let toml = toml::to_string(&properties).unwrap();
        assert_eq!(toml::from_str::<GameProperties>(&toml).unwrap(), properties);
    }

    #[test]
    fn a_choice_that_is_gone_is_still_understood() {
        let read: NvramSaveMode = serde_json::from_str("\"Diff\"").unwrap();
        assert_eq!(read, NvramSaveMode::Save);
    }

    #[test]
    fn automatic_is_offered_on_every_system() {
        let offered = BGFXBackend::available_backends();
        assert_eq!(offered[0], BGFXBackend::Auto);
        assert!(offered.len() > 1 && offered.len() < BGFXBackend::ALL.len());
        assert!(!(BGFXBackend::Metal.is_available() && BGFXBackend::D3D11.is_available()));
    }
}

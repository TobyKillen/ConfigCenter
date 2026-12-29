//! The settings worth showing, with readable names and values.
//!
//! Names, choices and defaults come from the cs2autoexec project (MIT, Copyright (c) 2026
//! SpiRaL), which generates its defaults from CS2 build 1.42.0.2 of 16 December 2026.

pub struct Setting {
    pub group: &'static str,
    pub name: &'static str,
    pub label: &'static str,
    /// What the game uses when nothing is saved. Empty when it depends on the PC.
    pub default: &'static str,
    /// `value=Label` pairs separated by `|`. Empty for plain numbers.
    choices: &'static str,
    /// Why a player might care. Settings with a note are listed as useful.
    pub note: &'static str,
}

const YES: &str = "0=No|1=Yes";
const ON: &str = "0=Off|1=On";
const HOLD: &str = "0=Hold|1=Toggle";
const SHOW: &str = "0=Never|1=If poor|2=Always";
const LEVEL: &str = "0=Low|1=Medium|2=High|3=Very high";

const fn s(
    group: &'static str,
    name: &'static str,
    label: &'static str,
    default: &'static str,
    choices: &'static str,
    note: &'static str,
) -> Setting {
    Setting { group, name, label, default, choices, note }
}

#[rustfmt::skip]
pub const SETTINGS: &[Setting] = &[
    s("Video", "setting.mat_vsync", "V-Sync", "", ON, "Stops tearing but adds input delay."),
    s("Video", "setting.r_low_latency", "NVIDIA Reflex", "", "0=Off|1=On|2=On + Boost", "Lowers input delay on NVIDIA cards."),
    s("Video", "fps_max", "Max FPS in game", "120", "", "0 means no limit. A limit below your refresh rate wastes the monitor."),
    s("Video", "fps_max_ui", "Max FPS in menus", "0", "", "A limit here keeps the PC cooler and quieter in menus."),
    s("Video", "r_player_visibility_mode", "Boost player contrast", "1", ON, "Makes players easier to see against the map."),
    s("Video", "r_fullscreen_gamma", "Brightness (gamma)", "2.2", "", "Lower is brighter. Only works in exclusive fullscreen."),
    s("Video", "setting.videocfg_shadow_quality", "Shadow quality", "", LEVEL, ""),
    s("Video", "setting.videocfg_dynamic_shadows", "Dynamic shadows", "", "0=Sun only|1=All", "All can show a player's shadow before you see the player."),
    s("Video", "setting.videocfg_texture_detail", "Model and texture detail", "", LEVEL, ""),
    s("Video", "setting.r_texturefilteringquality", "Texture filtering", "", "0=Bilinear|1=Trilinear|2=Anisotropic 2x|3=Anisotropic 4x|4=Anisotropic 8x|5=Anisotropic 16x", ""),
    s("Video", "setting.shaderquality", "Shader detail", "", "0=Low|1=High", ""),
    s("Video", "setting.videocfg_particle_detail", "Particle detail", "", LEVEL, ""),
    s("Video", "setting.videocfg_ao_detail", "Ambient occlusion", "", "0=Off|2=Medium|3=High", ""),
    s("Video", "setting.videocfg_hdr_detail", "High dynamic range", "", "3=Performance|-1=Quality", ""),
    s("Video", "setting.videocfg_fsr_detail", "FidelityFX Super Resolution", "", "0=Off|1=Ultra quality|2=Quality|3=Balanced|4=Performance", "Raises FPS by drawing fewer pixels, so distant players look softer."),

    s("Mouse and movement", "sensitivity", "Mouse sensitivity", "1.25", "", ""),
    s("Mouse and movement", "zoom_sensitivity_ratio", "Scoped sensitivity", "1", "", "Multiplies your sensitivity while scoped in."),
    s("Mouse and movement", "option_duck_method", "Crouch", "0", HOLD, ""),
    s("Mouse and movement", "option_speed_method", "Walk", "0", HOLD, ""),
    s("Mouse and movement", "cl_debounce_zoom", "Holding the zoom key", "1", "0=Keeps zooming|1=Zooms once", ""),

    s("Crosshair behaviour", "cl_crosshair_recoil", "Follow recoil", "1", YES, "Moves the crosshair with the spray so you can see where shots go."),
    s("Crosshair behaviour", "cl_crosshair_friendly_warning", "Friendly fire warning", "1", ON, ""),
    s("Crosshair behaviour", "cl_show_observer_crosshair", "Show other players' crosshairs", "2", "0=No|1=Friends and party|2=Everyone", ""),
    s("Crosshair behaviour", "cl_crosshair_sniper_width", "Sniper scope line thickness", "1", "", "2 is easier to see at high resolutions."),
    s("Crosshair behaviour", "cl_sniper_show_inaccuracy", "Show sniper inaccuracy", "1", YES, ""),
    s("Crosshair behaviour", "cl_sniper_auto_rezoom", "Zoom back in after a shot", "1", YES, ""),
    s("Crosshair behaviour", "cl_grenadecrosshair_keepusercrosshair", "Keep normal crosshair with grenades", "1", YES, ""),
    s("Crosshair behaviour", "cl_grenadecrosshair_smoke", "Smoke line-up crosshair", "1", YES, "Shows a large crosshair for lining up throws after a short hold."),

    s("Weapon view", "viewmodel_fov", "Weapon field of view", "60", "", "60 to 68. Higher makes the weapon smaller on screen."),
    s("Weapon view", "viewmodel_offset_x", "Weapon offset X", "1", "", ""),
    s("Weapon view", "viewmodel_offset_y", "Weapon offset Y", "1", "", ""),
    s("Weapon view", "viewmodel_offset_z", "Weapon offset Z", "-1", "", ""),
    s("Weapon view", "cl_prefer_lefthanded", "Preferred hand", "0", "0=Right|1=Left", ""),
    s("Weapon view", "r_drawtracers_firstperson", "First person tracers", "1", ON, ""),
    s("Weapon view", "cl_silencer_mode", "Detach silencer", "0", "0=Off|1=Secondary fire", "Off stops you removing the silencer by accident."),

    s("Radar and HUD", "cl_radar_always_centered", "Radar centred on you", "1", YES, "No shows more of the map when you stand near its edge."),
    s("Radar and HUD", "cl_radar_scale", "Radar zoom", "0.7", "", "Lower fits more of the map. About 0.4 shows most maps."),
    s("Radar and HUD", "cl_radar_rotate", "Radar rotates", "1", YES, ""),
    s("Radar and HUD", "cl_radar_icon_scale_min", "Radar icon size", "0.6", "", ""),
    s("Radar and HUD", "cl_hud_radar_scale", "Radar size", "1", "", ""),
    s("Radar and HUD", "cl_radar_square_with_scoreboard", "Square radar with scoreboard", "1", YES, ""),
    s("Radar and HUD", "hud_scaling", "HUD scale", "1", "", ""),
    s("Radar and HUD", "cl_hud_color", "HUD colour", "0", "0=Team|1=White|2=Bright white|3=Light blue|4=Blue|5=Purple|6=Red|7=Orange|8=Yellow|9=Green|10=Aqua|11=Pink|12=Teammate", ""),
    s("Radar and HUD", "cl_showloadout", "Always show inventory", "1", YES, ""),
    s("Radar and HUD", "cl_teamid_overhead_mode", "Teammates through walls", "3", "0=Off|1=Markers|2=Names and health|3=Names, health and equipment", "Shows where teammates are and what they carry."),
    s("Radar and HUD", "cl_teammate_colors_show", "Teammate colours", "1", "0=No|1=Colours|2=Colours and letters", ""),
    s("Radar and HUD", "cl_autohelp", "In-game hints", "1", YES, ""),
    s("Radar and HUD", "r_show_build_info", "Show build info", "1", YES, ""),

    s("Sound", "volume", "Master volume", "1", "", ""),
    s("Sound", "snd_headphone_eq", "EQ profile", "0", "0=Natural|1=Crisp|2=Smooth", "Changes the tone of the sound on headphones."),
    s("Sound", "snd_spatialize_lerp", "Left/right isolation", "0", "", "Higher separates left and right more on headphones."),
    s("Sound", "snd_steamaudio_enable_perspective_correction", "Perspective correction", "0", YES, ""),
    s("Sound", "snd_mute_losefocus", "Mute in background", "1", YES, "No lets you hear a match being found while alt-tabbed."),
    s("Sound", "snd_voipvolume", "Teammate voice volume", "1", "", ""),
    s("Sound", "snd_mute_mvp_music_live_players", "Mute MVP music while players are alive", "0", YES, "Keeps footsteps clear after the round is won."),
    s("Sound", "snd_tensecondwarning_volume", "Ten second warning volume", "0.04", "", "A cue that ten seconds are left on the round or bomb."),
    s("Sound", "snd_deathcamera_volume", "Death camera volume", "0.16", "", ""),
    s("Sound", "snd_roundstart_volume", "Round start music", "0", "", ""),
    s("Sound", "snd_roundend_volume", "Round end music", "0.16", "", ""),
    s("Sound", "snd_mvp_volume", "MVP music", "0.16", "", ""),
    s("Sound", "snd_menumusic_volume", "Menu music", "0.04", "", ""),

    s("Network and telemetry", "rate", "Max bandwidth", "80000", "786432=Unrestricted|524288=4 Mbps|393216=3 Mbps|327680=2.5 Mbps|262144=2 Mbps|196608=1.5 Mbps|131072=Below 1 Mbps|98304=Very restricted", "Unrestricted (786432) suits most home connections."),
    s("Network and telemetry", "cl_net_buffer_ticks", "Network buffering", "0", "0=None|1=1 tick|2=2 ticks", "Smooths an unstable connection but adds delay."),
    s("Network and telemetry", "mm_dedicated_search_maxping", "Max matchmaking ping", "150", "", "Lower keeps you on closer servers but queues can take longer."),
    s("Network and telemetry", "cl_hud_telemetry_frametime_show", "Show FPS and frame time", "1", SHOW, "Always gives you an FPS counter."),
    s("Network and telemetry", "cl_hud_telemetry_ping_show", "Show ping", "1", SHOW, ""),
    s("Network and telemetry", "cl_hud_telemetry_net_misdelivery_show", "Show packet loss", "1", SHOW, "Tells you if stutters come from the network."),
    s("Network and telemetry", "cl_predict_head_shot_fx", "Predict headshot effects", "0", YES, "Yes feels instant but can show hits that did not count."),
    s("Network and telemetry", "cl_predict_body_shot_fx", "Predict body shot effects", "0", YES, ""),
    s("Network and telemetry", "cl_predict_kill_ragdolls", "Predict deaths", "1", YES, ""),

    s("Game", "con_enable", "Developer console", "0", ON, "Needed to type commands and run practice configs."),
    s("Game", "cl_use_opens_buy_menu", "Use key opens buy menu", "0", YES, "No stops the menu opening when you pick up a weapon in spawn."),
    s("Game", "cl_buywheel_nonumberpurchasing", "Number keys in buy menu", "0", "0=Buy items|1=Ignored", ""),
    s("Game", "cl_player_ping_mute", "Teammate pings", "0", "0=Shown with sound|1=Muted|2=Off", ""),
    s("Game", "cl_mute_enemy_team", "Mute enemy team", "0", YES, ""),
    s("Game", "cl_sanitize_player_names", "Clean player names", "0", YES, ""),
    s("Game", "voice_always_sample_mic", "Streamlined push to talk", "0", YES, "Yes avoids a small stutter when you press the talk key."),
];

impl Setting {
    pub fn choices(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.choices.split('|').filter_map(|choice| choice.split_once('='))
    }

    /// Lowest, highest and step for number settings.
    #[rustfmt::skip]
    pub fn range(&self) -> (f64, f64, f64) {
        match self.name {
            "fps_max" | "fps_max_ui" => (0.0, 1000.0, 1.0),
            "r_fullscreen_gamma" => (1.0, 4.0, 0.05),
            "sensitivity" => (0.01, 8.0, 0.01),
            "zoom_sensitivity_ratio" => (0.01, 3.0, 0.01),
            "cl_crosshair_sniper_width" => (1.0, 6.0, 1.0),
            "viewmodel_fov" => (60.0, 68.0, 1.0),
            "viewmodel_offset_x" => (-2.0, 2.5, 0.5),
            "viewmodel_offset_y" | "viewmodel_offset_z" => (-2.0, 2.0, 0.5),
            "cl_radar_scale" => (0.25, 1.0, 0.01),
            "cl_radar_icon_scale_min" => (0.4, 1.25, 0.05),
            "cl_hud_radar_scale" => (0.8, 1.3, 0.01),
            "hud_scaling" => (0.9, 1.1, 0.01),
            "snd_voipvolume" => (0.0, 2.0, 0.01),
            "mm_dedicated_search_maxping" => (25.0, 350.0, 1.0),
            _ => (0.0, 1.0, 0.01),
        }
    }

    /// The value in plain words, when it has a name.
    pub fn describe(&self, value: &str) -> String {
        let named = self
            .choices()
            .find(|(key, _)| same(key, value))
            .map(|(_, label)| label.to_owned());
        named.unwrap_or_else(|| match self.name {
            "fps_max" | "fps_max_ui" if same(value, "0") => "No limit".into(),
            _ => value.to_owned(),
        })
    }
}

/// Compares numbers by value, so `1` equals `1.000`.
pub fn same(a: &str, b: &str) -> bool {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-6,
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// Common commands and what they do.
#[rustfmt::skip]
pub const ACTIONS: &[(&str, &str)] = &[
    ("+forward", "Move forward"), ("+back", "Move backward"), ("+left", "Move left"), ("+right", "Move right"),
    ("+sprint", "Walk"), ("+duck", "Crouch"), ("+jump", "Jump"), ("+use", "Use"), ("+attack", "Fire"),
    ("+attack2", "Secondary fire"), ("+reload", "Reload"), ("+quickinv", "Radial weapon menu"),
    ("invprev", "Previous weapon"), ("invnext", "Next weapon"), ("lastinv", "Last weapon used"),
    ("drop", "Drop weapon"), ("+lookatweapon", "Inspect weapon"), ("switchhands", "Switch hands"),
    ("buymenu", "Buy menu"), ("autobuy", "Autobuy"), ("rebuy", "Rebuy"), ("slot1", "Primary weapon"),
    ("slot2", "Pistol"), ("slot3", "Knife"), ("+fastswitch", "Quick knife (hold)"), ("slot4", "Cycle grenades"),
    ("slot5", "Bomb"), ("slot6", "HE grenade"), ("slot7", "Flashbang"), ("slot8", "Smoke"), ("slot9", "Decoy"),
    ("slot10", "Molotov / incendiary"), ("slot11", "Zeus x27"), ("slot12", "Healthshot"),
    ("slot13", "Utility items"), ("+spray_menu", "Graffiti"), ("+showscores", "Scoreboard"),
    ("toggleradarscale", "Radar zoom"), ("callvote", "Call vote"), ("vote option1", "Vote yes"),
    ("vote option2", "Vote no"), ("teammenu", "Choose team"), ("toggleconsole", "Console"),
    ("player_ping", "Ping"), ("+voicerecord", "Talk"), ("messagemode", "Chat to everyone"),
    ("messagemode2", "Chat to team"), ("radio", "Radio message"), ("radio1", "Radio: commands"),
    ("radio2", "Radio: standard"), ("radio3", "Radio: reports"), ("+radialradio", "Chat wheel 1"),
    ("+radialradio2", "Chat wheel 2"), ("+radialradio3", "Chat wheel 3"),
    ("clutch_mode_toggle", "Mute incoming chat"), ("+cl_show_team_equipment", "Team equipment"),
    ("show_loadout_toggle", "Toggle inventory"), ("noclip", "Fly through walls (practice)"),
    ("sv_rethrow_last_grenade", "Rethrow last grenade (practice)"), ("cancelselect", "Menu / cancel"),
];

/// A readable name for the action behind a bind.
pub fn action(command: &str) -> Option<&'static str> {
    ACTIONS.iter().find(|(name, _)| name.eq_ignore_ascii_case(command)).map(|(_, label)| *label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_values_read_well() {
        let mut names: Vec<_> = SETTINGS.iter().map(|s| s.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SETTINGS.len());
        let find = |name| SETTINGS.iter().find(|s| s.name == name).unwrap();
        assert_eq!(find("setting.r_low_latency").describe("2"), "On + Boost");
        assert_eq!(find("fps_max").describe("0"), "No limit");
        assert_eq!(find("cl_radar_scale").describe("0.4"), "0.4");
        for setting in SETTINGS.iter().filter(|s| s.choices().next().is_none()) {
            let (low, high, _) = setting.range();
            let default: f64 = setting.default.parse().unwrap();
            assert!(low <= default && default <= high, "{}", setting.name);
        }
        assert!(same("1", "1.000") && !same("1", "1.1"));
    }
}

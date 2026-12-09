use std::path::PathBuf;
use tauri_app_lib::engine::detector::ModDetector;
use tauri_app_lib::engine::profiles::get_default_profiles;

#[test]
fn test_clean_mod_name_nexus_download_tokens() {
    let raw = "2B in Neurolink Suit (Stellar Blade) 815 1 2026-08-15T17-36Z uhO0pkP6n";
    let clean = ModDetector::clean_mod_name(raw);
    assert_eq!(clean, "2B in Neurolink Suit (Stellar Blade)");
}

#[test]
fn test_clean_mod_name_nexus_id_and_timestamp() {
    let raw = "2Bayonetta with Glasses-719-1-0-1757290038";
    let clean = ModDetector::clean_mod_name(raw);
    assert_eq!(clean, "2Bayonetta with Glasses");
}

#[test]
fn test_clean_mod_name_underscores_and_parentheses() {
    let raw = "A2_Vanilla(Dirty)_2024-05-12_abcdef12345678";
    let clean = ModDetector::clean_mod_name(raw);
    assert_eq!(clean, "A2 Vanilla (Dirty)");
}

#[test]
fn test_detect_nier_flat_2b_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    // Estructura plana típica que rompe Vortex
    let entries = vec![
        "pl000d.dat".to_string(),
        "pl000d.dtt".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "PGR Lucia Replace2B 815 1 2026-08-15T17-36Z kADvbZGdV.rar");

    assert_eq!(proposal.clean_name, "PGR Lucia Replace2B");
    assert_eq!(proposal.primary_category, "2B");
    assert!(proposal.is_flat_structure);
    assert_eq!(proposal.file_mappings.len(), 2);

    let map0 = &proposal.file_mappings[0];
    assert_eq!(map0.file_name, "pl000d.dat");
    assert_eq!(map0.target_relative_path, "data/pl/pl000d.dat");

    let map1 = &proposal.file_mappings[1];
    assert_eq!(map1.file_name, "pl000d.dtt");
    assert_eq!(map1.target_relative_path, "data/pl/pl000d.dtt");
}

#[test]
fn test_detect_nier_nested_a2_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "NieRAutomata/data/pl/pl010d.dat".to_string(),
        "NieRAutomata/data/pl/pl010d.dtt".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "Akeha for A2-500-1-0.zip");
    assert_eq!(proposal.clean_name, "Akeha for A2");
    assert_eq!(proposal.primary_category, "A2");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "data/pl/pl010d.dat");
}

#[test]
fn test_detect_nier_reshade_preset() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "NieR Fantasy ReShade.ini".to_string(),
        "reshade-shaders/Shaders/LUT.fx".to_string(),
        "reshade-shaders/Textures/lut.png".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "NieR Fantasy ReShade.zip");
    assert_eq!(proposal.primary_category, "ReShade");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "NieR Fantasy ReShade.ini");
    assert_eq!(proposal.file_mappings[1].target_relative_path, "reshade-shaders/Shaders/LUT.fx");
}

#[test]
fn test_detect_nier_weapon_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "wp0260.dat".to_string(),
        "wp0260.dtt".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "Sword (wp0260) - Akeha.zip");
    assert_eq!(proposal.primary_category, "Weapon");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "data/wp/wp0260.dat");
}

#[test]
fn test_detect_silksong_dll_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let silksong = profiles.iter().find(|p| p.id == "silksong").unwrap();

    let entries = vec![
        "CustomKnight.dll".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, silksong, "CustomKnight-1.2.zip");
    assert_eq!(proposal.primary_category, "Mods");
    assert_eq!(
        proposal.file_mappings[0].target_relative_path,
        "BepInEx/plugins/CustomKnight-1.2/CustomKnight.dll"
    );
}

#[test]
fn test_detect_modular_pack_outfit_and_weapon() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "pl000d.dat".to_string(),
        "pl000d.dtt".to_string(),
        "wp0070.dat".to_string(),
        "wp0070.dtt".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "2B Combat Dress and Katana Pack.zip");
    assert_eq!(proposal.components.len(), 2);
    assert_eq!(proposal.components[0].category, "2B");
    assert_eq!(proposal.components[1].category, "Weapon");
}

#[test]
fn test_detect_fomod_lite_variants() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "Option Con Falda/pl000d.dat".to_string(),
        "Option Con Falda/pl000d.dtt".to_string(),
        "Option Sin Falda/pl000d.dat".to_string(),
        "Option Sin Falda/pl000d.dtt".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "2B Maid Outfit Variants.zip");
    assert!(proposal.variants.len() >= 2);
}

#[test]
fn test_detect_nier_lodmod_plugin() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "LodMod.ini".to_string(),
        "xinput1_4.dll".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "Automata-LodMod-165-0-77-5-1735827200.zip");
    assert_eq!(proposal.primary_category, "Plugins");
    assert_eq!(proposal.file_mappings.len(), 2);
    assert_eq!(proposal.file_mappings[0].target_relative_path, "LodMod.ini");
    assert_eq!(proposal.file_mappings[1].target_relative_path, "dinput8.dll");
}

#[test]
fn test_detect_replicant_character_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let replicant = profiles.iter().find(|p| p.id == "nier_replicant").unwrap();

    let entries = vec![
        "chr0000.arc".to_string(),
        "chr0000.bxon".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, replicant, "Papa Nier Gestalt Replacement-13-1-0.zip");
    assert_eq!(proposal.clean_name, "Papa Nier Gestalt Replacement");
    assert_eq!(proposal.primary_category, "Chr");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "data/chr/chr0000.arc");
}

#[test]
fn test_detect_replicant_weapon_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let replicant = profiles.iter().find(|p| p.id == "nier_replicant").unwrap();

    let entries = vec![
        "wp0010.arc".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, replicant, "Kaine Dual Swords-25-1-0.zip");
    assert_eq!(proposal.clean_name, "Kaine Dual Swords");
    assert_eq!(proposal.primary_category, "Weapon");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "data/wp/wp0010.arc");
}

#[test]
fn test_detect_replicant_special_k_plugin_and_textures() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let replicant = profiles.iter().find(|p| p.id == "nier_replicant").unwrap();

    // Special K DLL
    let entries_plugin = vec![
        "dxgi.dll".to_string(),
        "dxgi.ini".to_string(),
    ];
    let prop_plug = ModDetector::analyze_entries(&entries_plugin, replicant, "Radical Replicant Special K.zip");
    assert_eq!(prop_plug.primary_category, "Plugins");

    // HD Textures
    let entries_tex = vec![
        "button_prompts_ps5.dds".to_string(),
    ];
    let prop_tex = ModDetector::analyze_entries(&entries_tex, replicant, "DualSense Prompts.zip");
    assert_eq!(prop_tex.primary_category, "Texture");
    assert!(prop_tex.file_mappings[0].target_relative_path.contains("SK_Res/inject/textures/NieR Replicant"));
}

#[test]
fn test_detect_wax_plugin() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "wax.dll".to_string(),
        "wax.ini".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "Wolf's Automata eXtensions (WAX)-744-1-0.zip");
    assert_eq!(proposal.primary_category, "Plugins");
    assert_eq!(proposal.clean_name, "Wolf's Automata eXtensions (WAX)");
    assert_eq!(proposal.file_mappings.len(), 2);
    // wax.dll se mapea a dxgi.dll para coexistir con LodMod (dinput8.dll)
    let map_dll = proposal.file_mappings.iter().find(|m| m.internal_path == "wax.dll").unwrap();
    assert_eq!(map_dll.target_relative_path, "dxgi.dll");
}
#[test]
fn test_detect_wolfs_limit_break_plugin() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let nier = profiles.iter().find(|p| p.id == "nier_automata").unwrap();

    let entries = vec![
        "NieRAutomata.exe".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, nier, "Wolf's Limit Break - Patched EXE-70-0-2-1626538390.zip");
    assert_eq!(proposal.primary_category, "Plugins");
    assert_eq!(proposal.clean_name, "Wolf's Limit Break - Patched EXE");
    assert_eq!(proposal.file_mappings.len(), 1);
    assert_eq!(proposal.file_mappings[0].target_relative_path, "NieRAutomata.exe");
    assert_eq!(proposal.confidence, 1.0);
}

#[test]
fn test_detect_alice_upk_package_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let alice = profiles.iter().find(|p| p.id == "alice_madness_returns").expect("Alice profile must exist");

    let entries = vec![
        "CookedPC/Packages/Character/Alice_CustomDress.upk".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, alice, "Custom Alice Dress-12-1-0.zip");
    assert_eq!(proposal.primary_category, "Packages");
    assert_eq!(proposal.clean_name, "Custom Alice Dress");
    assert_eq!(proposal.file_mappings.len(), 1);
    assert_eq!(proposal.file_mappings[0].target_relative_path, "AliceGame/CookedPC/Packages/Character/Alice_CustomDress.upk");
}

#[test]
fn test_detect_alice_texmod_skin() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let alice = profiles.iter().find(|p| p.id == "alice_madness_returns").expect("Alice profile must exist");

    let entries = vec![
        "Late_But_Lucky_Dark.tpf".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, alice, "Late But Lucky Dark Skin.rar");
    assert_eq!(proposal.primary_category, "TexMod");
    assert_eq!(proposal.clean_name, "Late But Lucky Dark Skin");
    assert_eq!(proposal.file_mappings.len(), 1);
    assert_eq!(proposal.file_mappings[0].target_relative_path, "Binaries/Win32/Late_But_Lucky_Dark.tpf");
}

#[test]
fn test_detect_alice_config_ini_mod() {
    let profiles = get_default_profiles(&PathBuf::from("C:\\MockAppData"));
    let alice = profiles.iter().find(|p| p.id == "alice_madness_returns").expect("Alice profile must exist");

    let entries = vec![
        "DefaultEngine.ini".to_string(),
    ];

    let proposal = ModDetector::analyze_entries(&entries, alice, "Alice 60FPS and DLC Unlock Config.zip");
    assert_eq!(proposal.primary_category, "Config");
    assert_eq!(proposal.file_mappings[0].target_relative_path, "AliceGame/Config/DefaultEngine.ini");
}

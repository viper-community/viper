fn main() {
    let a: Vec<String> = std::env::args().collect();
    let exe = std::fs::read(&a[1]).unwrap();
    let dlls: Vec<Vec<u8>> = a[3..].iter().map(|p| std::fs::read(p).unwrap()).collect();
    let mods: Vec<viper_patch::ModInput> = dlls.iter().enumerate().map(|(i, d)| viper_patch::ModInput { name: a[3 + i].clone(), dll: d, config: String::new() }).collect();
    let (out, _) = viper_patch::patch_mods(&exe, &mods, &viper_layout::game::SUPPORTED).unwrap();
    std::fs::write(&a[2], &out).unwrap();
    let info = viper_patch::inspect(&out).unwrap();
    println!("{} mods -> {:?}", mods.len(), info.sections.len());
}

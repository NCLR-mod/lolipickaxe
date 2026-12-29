pub const ID: &str = "lolipickaxe:loli_pickaxe";
pub const BEDROCK: &str = "minecraft:bedrock";

pub fn can_mine(id: &str, speed: Option<f32>) -> bool {
    id == BEDROCK || speed.is_some_and(|v| v > 0. && v.is_finite())
}
pub const MAX_RADIUS: i32 = 5;
pub const SWEEP: f64 = 1024.0;
pub const GUARD: f64 = 5.0;
pub const BUDGET: usize = 48;
pub const PAGE: usize = 45;
pub const PAGES: usize = 180;
pub const CAPACITY: usize = PAGE*PAGES;

pub fn turn_page(page: usize, slot: i32) -> Option<usize> {
    let delta = match slot {45=>-1,46=>-10,52=>10,53=>1,_=>return None};
    page.checked_add_signed(delta).filter(|&p|p<PAGES)
}

pub fn inventory(slot: i32) -> Option<u32> {
    match slot {
        54..=80 => Some((slot-45) as u32),
        81..=89 => Some((slot-81) as u32),
        _ => None,
    }
}

pub fn enemy(id: &str, hostile: bool, owned: bool, named: bool) -> bool {
    hostile && !owned && !named && !matches!(id,
        "minecraft:player" | "minecraft:villager" | "minecraft:wandering_trader" |
        "minecraft:item" | "minecraft:armor_stand" | "minecraft:wolf" | "minecraft:cat" |
        "minecraft:parrot" | "minecraft:horse" | "minecraft:allay" |
        "minecraft:zombified_piglin" | "minecraft:piglin" | "minecraft:enderman")
}

pub fn inside(a: [f64;3], b: [f64;3], radius: f64) -> bool {
    (0..3).map(|i| (a[i]-b[i]).powi(2)).sum::<f64>() <= radius*radius
}

pub fn cube(origin: [i32;3], radius: i32) -> Vec<[i32;3]> {
    let r = radius.clamp(0, MAX_RADIUS);
    let mut out = Vec::new();
    for x in -r..=r {
        for y in -r..=r {
            for z in -r..=r {
                if [x,y,z] != [0;3] {
                    out.push([origin[0]+x,origin[1]+y,origin[2]+z]);
                }
            }
        }
    }
    out.sort_unstable_by_key(|q| std::cmp::Reverse(
        (0..3).map(|i| (q[i]-origin[i]).pow(2)).sum::<i32>()));
    out
}

pub fn smelt(id: &str) -> Option<&'static str> {
    match id {
        "minecraft:raw_iron" => Some("minecraft:iron_ingot"),
        "minecraft:raw_gold" => Some("minecraft:gold_ingot"),
        "minecraft:raw_copper" => Some("minecraft:copper_ingot"),
        "minecraft:ancient_debris" => Some("minecraft:netherite_scrap"),
        _ => None
    }
}

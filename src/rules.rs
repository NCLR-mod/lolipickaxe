pub const ID: &str = "lolipickaxe:loli_pickaxe";
pub const BEDROCK: &str = "minecraft:bedrock";

pub fn can_mine(id: &str, speed: Option<f32>) -> bool {
    id == BEDROCK || speed.is_some_and(|v| v > 0. && v.is_finite())
}
pub const MAX_RADIUS: i32 = 5;
pub const SWEEP: f64 = 1024.0;
pub const GUARD: f64 = 5.0;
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

pub const BONUSES: &[(&str,&str)] = &[
    ("spawner","minecraft:spawner"),
    ("coal_ore","minecraft:coal_block"),
    ("iron_ore","minecraft:iron_block"),
    ("gold_ore","minecraft:gold_block"),
    ("diamond_ore","minecraft:diamond_block"),
    ("copper_ore","minecraft:copper_block"),
    ("lapis_ore","minecraft:lapis_block"),
    ("redstone_ore","minecraft:redstone_block"),
    ("emerald_ore","minecraft:emerald_block"),
    ("nether_quartz_ore","minecraft:quartz_block"),
    ("ancient_debris","minecraft:netherite_block"),
];

pub fn bonus(id: &str) -> Option<&'static str> {
    let path = id.strip_prefix("minecraft:")?;
    let key = match path.strip_prefix("deepslate_") {
        Some(ore) if ore.ends_with("_ore") && !ore.starts_with("nether_") => ore,
        Some(_) => return None,
        None => path,
    };
    BONUSES.iter().find(|(ore,_)|*ore==key).map(|(_,item)|*item)
}

// Bound the number of output slots a single third-party recipe can allocate.
pub fn furnace_yield(count: u32, per_unit: u32, roll: u32, limit: u32) -> Option<(u32,u32)> {
    let units = count.checked_mul(roll)?;
    let total = units.checked_mul(per_unit)?;
    if limit==0 || total==0 || total.div_ceil(limit)>128 {return None}
    Some((units,total))
}

pub fn furnace_roll(mut seed: u64, amplify: bool) -> u32 {
    if !amplify {return 1}
    seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((seed ^ (seed >> 31)) % 34).max(1) as u32
}

pub const TOOLS: [&str;5] = [
    "lolipickaxe:starter_pickaxe",
    "lolipickaxe:emerald_pickaxe",
    "lolipickaxe:inferno_pickaxe",
    "lolipickaxe:astral_pickaxe",
    ID,
];

pub fn tier(id: &str) -> usize {
    TOOLS.iter().position(|&key|key==id).map_or(0,|i|i+1)
}

pub fn radius_limit(tier: usize) -> i32 {
    match tier {
        2 => 1,
        3 => 2,
        4 => 3,
        5 => MAX_RADIUS,
        _ => 0,
    }
}

// pop() processes the clicked position before any neighbours.
pub fn region(origin: [i32;3], radius: i32) -> Vec<[i32;3]> {
    let mut positions = cube(origin,radius);
    positions.push(origin);
    positions
}

pub fn direct_hit(marked: Option<u32>, target: u32, attacker: u32, damage: f32) -> bool {
    marked==Some(target) && target!=attacker && damage.is_finite() && damage>0.
}

// Only a deliberate hit can target ordinary animals. Never pass pets or villagers
// into the high damage path. Area skills keep their separate hostile-only filter.
pub fn melee(id: &str, owned: bool, named: bool) -> bool {
    !owned && !named && !matches!(id,
        "minecraft:player" | "minecraft:villager" | "minecraft:wandering_trader" |
        "minecraft:armor_stand" | "minecraft:allay" | "minecraft:wolf" | "minecraft:cat" |
        "minecraft:parrot" | "minecraft:horse" | "minecraft:donkey" | "minecraft:mule" |
        "minecraft:llama" | "minecraft:camel" | "minecraft:happy_ghast")
}

#![allow(dead_code)]
#[path = "rules.rs"]
mod rules;
use rules::*;

#[unsafe(no_mangle)]
pub extern "C" fn verify() -> i32 {
    // Check every cell against an independently enumerated bounding box.
    let origin = [2, -41, 90];
    for (radius, count) in [(-1,0),(0,0),(1,26),(2,124),(3,342),(4,728),(5,1330),(20,1330)] {
        let points = cube(origin,radius);
        if points.len() != count || points.contains(&origin) {return 1}
        let set: std::collections::BTreeSet<_> = points.iter().copied().collect();
        if set.len()!=count {return 2}
        let limit = radius.clamp(0,5);
        for pos in set {
            if (0..3).any(|i|(pos[i]-origin[i]).abs()>limit) {return 3}
        }
    }
    for name in ["player","wolf","cat","parrot","villager","wandering_trader","item",
                 "armor_stand","horse","allay","enderman","piglin","zombified_piglin"] {
        if enemy(&format!("minecraft:{name}"),true,false,false) {return 4}
    }
    if enemy("minecraft:cow",false,false,false) || enemy("mod:pet",true,true,false)
        || enemy("minecraft:skeleton",true,false,true) {return 5}
    if !enemy("minecraft:zombie",true,false,false) {return 6}
    if !inside([0.;3],[1024.,0.,0.],SWEEP) || inside([0.;3],[1024.,1.,0.],SWEEP)
        || inside([0.;3],[900.,900.,0.],SWEEP) {return 7}
    if !inside([1.,0.,0.],[4.,4.,0.],GUARD) || inside([0.;3],[0.,0.,5.01],GUARD) {return 8}
    if bonus("minecraft:diamond_ore")!=Some("minecraft:diamond_block")
        || bonus("minecraft:deepslate_iron_ore")!=Some("minecraft:iron_block")
        || bonus("minecraft:ancient_debris")!=Some("minecraft:netherite_block")
        || bonus("minecraft:diamond_block").is_some() || bonus("other:coal_ore").is_some()
        || bonus("minecraft:nether_gold_ore").is_some() {return 9}
    let rolls:std::collections::BTreeSet<_>=(0..4096).map(|s|furnace_roll(s,true)).collect();
    if (0..4096).any(|s|furnace_roll(s,false)!=1) {return 17}
    if rolls!=(1..=33).collect() {return 13}
    if furnace_yield(64,1,33,64)!=Some((2112,2112))
        || furnace_yield(4,2,3,16)!=Some((12,24))
        || furnace_yield(64,1,33,1).is_some() || furnace_yield(1,1,1,0).is_some()
        || furnace_yield(u32::MAX,2,33,64).is_some() {return 14}
    if turn_page(0,45).is_some() || turn_page(179,53).is_some()
        || turn_page(0,52)!=Some(10) || turn_page(179,46)!=Some(169)
        || turn_page(8,46).is_some() || turn_page(170,52).is_some() {return 10}
    let slots:std::collections::BTreeSet<_>=(54..90).filter_map(inventory).collect();
    if slots.len()!=36 || inventory(54)!=Some(9) || inventory(80)!=Some(35)
        || inventory(81)!=Some(0) || inventory(89)!=Some(8) || inventory(90).is_some()
        || inventory(53).is_some() || CAPACITY!=8100 {return 11}
    if !can_mine("minecraft:bedrock",Some(-1.)) || !can_mine("minecraft:bedrock",None)
        || can_mine("minecraft:barrier",Some(-1.)) || can_mine("minecraft:end_portal_frame",Some(-1.))
        || can_mine("test:bedrock",Some(-1.)) || !can_mine("minecraft:stone",Some(1.5)) {return 12}
    if tier("minecraft:iron_pickaxe")!=0 || tier(ID)!=5 || radius_limit(0)!=0 {return 15}
    for (i,limit) in [0,1,2,3,5].into_iter().enumerate() {
        if tier(TOOLS[i])!=i+1 || radius_limit(i+1)!=limit {return 16}
    }
    if !melee("minecraft:cow",false,false) || !melee("minecraft:zombie",false,false)
        || melee("minecraft:player",false,false) || melee("minecraft:villager",false,false)
        || melee("minecraft:wolf",false,false) || melee("mod:pet",true,false)
        || melee("minecraft:cow",false,true) {return 18}
    for (r,n) in [(0,1),(1,27),(2,125),(3,343),(4,729),(5,1331)] {
        let coords = region(origin,r);
        if coords.last()!=Some(&origin) || coords.into_iter().collect::<std::collections::BTreeSet<_>>().len()!=n {return 19}
    }
    if !direct_hit(Some(2),2,1,1.) || direct_hit(None,2,1,1.) || direct_hit(Some(2),3,1,1.)
        || direct_hit(Some(1),1,1,1.) || direct_hit(Some(2),2,1,0.) || direct_hit(Some(2),2,1,f32::NAN) {return 20}
    0
}

use super::*;

static FLIGHT: AttachmentType<i32> = AttachmentType {
    namespace: "lolipickaxe", name: "flight", default: || 0,
    codec: Some(AttachmentCodec {
        encode: |n| Ok([("granted".into(), Tag::Int(*n))].into()),
        decode: |d| match d.get(&"granted".into()) {
            Some(Tag::Int(v)) => Ok(*v), _ => Err(AttachmentError::Decode)
        },
    }),
    copy_on_death: false, sync: false,
};

pub fn flight(h: &mut dyn ServerHost, p: PlayerRef, on: bool) {
    let Some(mut a) = p.abilities(h) else { return };
    let key = Holder::Player(p.uuid());
    if on {
        if !a.may_fly && FLIGHT.set(h,key,1).is_ok() {
            a.may_fly = true;
            if !p.set_abilities(h,a) { let _ = FLIGHT.remove(h,key); }
        }
    } else if FLIGHT.get_existing(h,key).ok().flatten() == Some(1) {
        if matches!(p.game_mode(h),Some(GameMode::Survival | GameMode::Adventure))
            && !a.instabuild && !a.invulnerable {
            a.may_fly = false;
            a.flying = false;
            if !p.set_abilities(h,a) { return }
            p.entity().reset_fall_distance(h);
        }
        let _ = FLIGHT.remove(h,key);
    }
}

pub fn restore(h: &mut dyn ServerHost, p: PlayerRef) {
    let ent = p.entity();
    let Some(l) = h.living(ent) else { return };
    if let Some(max) = l.max_health(h) {
        if l.health(h).is_some_and(|hp| hp>0. && hp<max) { let _ = l.set_health(h,max); }
    }
    if let Some(air) = ent.max_air_supply(h) {
        if ent.air_supply(h).is_some_and(|v| v<air) { ent.set_air_supply(h,air); }
    }
    if ent.fire_ticks(h).is_some_and(|v| v>0) { ent.extinguish_fire(h); }
    if ent.ticks_frozen(h).is_some_and(|v| v>0) { ent.set_ticks_frozen(h,0); }
    ent.reset_fall_distance(h);
    if p.food(h).is_some_and(|f| f.level<20 || f.saturation<20.) {
        p.set_food_level(h,20);
        p.set_saturation(h,20.);
    }
}

// The only route to damage. Never create lightning, explosions, or sweeping melee hits.
pub fn target(h: &dyn Host, ent: EntityRef) -> bool {
    let Some(l) = h.living(ent) else { return false };
    let Some(kind) = ent.kind(h) else { return false };
    let id = kind.id(h);
    rules::enemy(&id, h.entity_type_is_enemy(&id), l.owner(h).is_some(),
                 !matches!(ent.custom_name(h),Ok(None))) &&
        l.health(h).is_some_and(|hp| hp>0.)
}

pub fn strike(h: &mut dyn ServerHost, p: PlayerRef, ent: EntityRef) -> bool {
    if ent == p.entity() || !target(h,ent) { return false }
    let source = Some(p.entity());
    ent.hurt(h,"minecraft:player_attack",1_000_000.,source,source) == Some(true)
}

pub fn sweep(h: &mut dyn ServerHost, p: PlayerRef, radius: f64) -> usize {
    let (Some(level),Some(center)) = (p.level(h),p.entity().position(h)) else {return 0};
    let low = center.map(|x| x-radius);
    let high = center.map(|x| x+radius);
    let Some(list) = level.entities_in(h,low,high) else {return 0};
    let mut hits = 0;
    for ent in list {
        if ent.position(h).is_some_and(|q| rules::inside(center,q,radius)) && strike(h,p,ent) {
            hits += 1;
        }
    }
    hits
}

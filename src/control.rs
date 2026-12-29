use super::*;

#[derive(Default,Copy,Clone)]
pub struct Mode { pub radius: i32, pub guard: bool }

fn data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into())) {
        Some(Tag::Compound(d)) => d.clone(), _ => Compound::default(),
    }
}

impl Mode {
    pub fn read(stack: &ItemStack) -> Self {
        let d = data(stack);
        let radius = match d.get(&"lolipickaxe:radius".into()) {
            Some(Tag::Int(r)) => (*r).clamp(0,rules::MAX_RADIUS), _ => 0
        };
        Self { radius, guard: matches!(d.get(&"lolipickaxe:guard".into()),Some(Tag::Int(1))) }
    }
    pub fn save(self, stack: &mut ItemStack) -> bool {
        let mut d = data(stack);
        d.insert("lolipickaxe:radius".into(),Tag::Int(self.radius));
        d.insert("lolipickaxe:guard".into(),Tag::Int(self.guard as i32));
        stack.apply_components(&[("minecraft:custom_data".into(),Tag::Compound(d))].into()).is_ok()
    }
    pub fn label(self) -> Text {
        let n = Text::literal((self.radius*2+1).to_string());
        let state = Text::translate(if self.guard {"loli.on"} else {"loli.off"},vec![]);
        Text::translate("loli.mode",vec![n.clone(),n.clone(),n,state])
    }
}

pub fn activate(side: HostSide, uuid: u128, hand: Hand, block: bool) -> Option<InteractionResult> {
    if hand != Hand::Main {return None}
    let HostSide::Server(h) = side else {return Some(InteractionResult::Success)};
    let p = h.player(uuid)?;
    if p.game_mode(h) == Some(GameMode::Spectator) {return None}
    let mut stack = held(h,p)?;
    if p.item_cooldown_percent(h,rules::ID).unwrap_or(0.) > 0. {
        return Some(InteractionResult::Consume)
    }
    let msg = if p.entity().is_crouching(h) == Some(true) {
        let mut mode = Mode::read(&stack);
        if block {
            if vault::open(h,p).is_err() {
                let _ = p.action_bar(h,Text::translate("loli.refused",vec![]));
            }
            return Some(InteractionResult::Consume)
        }
        mode.radius = (mode.radius+1) % (rules::MAX_RADIUS+1);
        let l = h.living(p.entity())?;
        if !mode.save(&mut stack) || !l.set_hand_item(h,hand,Some(stack)).unwrap_or(false) {
            return Some(InteractionResult::Fail)
        }
        let _ = p.set_item_cooldown(h,rules::ID,5);
        mode.label()
    } else {
        let _ = p.set_item_cooldown(h,rules::ID,20);
        let count = power::sweep(h,p,rules::SWEEP);
        if let (Some(level), Some(at)) = (p.level(h),p.entity().position(h)) {
            let _ = level.play_sound(h,"minecraft:block.amethyst_block.chime",at,SoundSource::Players,1.,1.4);
        }
        Text::translate("loli.hit",vec![Text::literal(count.to_string())])
    };
    let _ = p.action_bar(h,msg);
    Some(InteractionResult::Consume)
}

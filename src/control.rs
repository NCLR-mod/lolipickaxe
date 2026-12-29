use super::*;

#[derive(Default,Copy,Clone)]
pub struct Mode {
    pub radius: i32,
    pub guard: bool,
    pub furnace: bool,
    pub amplify: bool,
    pub collect: bool,
    pub dry: bool,
    pub guard_range: i32,
    pub counter: bool,
}

fn data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into())) {
        Some(Tag::Compound(d)) => d.clone(), _ => Compound::default(),
    }
}

pub fn exclusions(tool: &ItemStack) -> Compound {
    match data(tool).get(&"lolipickaxe:excluded".into()) {
        Some(Tag::Compound(ids)) => ids.clone(),
        _ => Compound::default(),
    }
}

pub fn toggle_filter(tool: &mut ItemStack, id: &str) -> Option<bool> {
    let mut ids = exclusions(tool);
    let excluded = ids.remove(&id.into()).is_none();
    if excluded {
        if ids.len()>=81 || rules::tier(id)>0 {return None}
        ids.insert(id.into(),Tag::Int(1));
    }
    let mut d = data(tool);
    d.insert("lolipickaxe:excluded".into(),Tag::Compound(ids));
    tool.apply_components(&[("minecraft:custom_data".into(),Tag::Compound(d))].into()).ok()?;
    Some(excluded)
}

impl Mode {
    pub fn read(stack: &ItemStack) -> Self {
        let d = data(stack);
        let radius = match d.get(&"lolipickaxe:radius".into()) {
            Some(Tag::Int(r)) => (*r).clamp(0,rules::MAX_RADIUS), _ => 0
        };
        let flag = |key: &str, default| match d.get(&key.into()) {
            Some(Tag::Int(v)) => *v != 0,
            _ => default,
        };
        Self {
            radius,
            guard: flag("lolipickaxe:guard",false),
            amplify: false,
            furnace: flag("lolipickaxe:furnace",true),
            collect: flag("lolipickaxe:collect",true),
            dry: flag("lolipickaxe:dry",false),
            counter: flag("lolipickaxe:counter",true),
            guard_range: match d.get(&"lolipickaxe:range".into()) {
                Some(Tag::Int(n)) => (*n).clamp(0,10),
                _ => rules::GUARD as i32,
            },
        }
    }
    pub fn limited(mut self, tier: usize) -> Self {
        self.radius = self.radius.clamp(0,rules::radius_limit(tier));
        self.furnace &= tier>=3;
        self.amplify = tier==rules::TOOLS.len();
        self.collect &= tier>=4;
        self.guard &= tier==5;
        self.counter &= tier==5;
        self
    }
    pub fn save(self, stack: &mut ItemStack) -> bool {
        let mut d = data(stack);
        d.insert("lolipickaxe:radius".into(),Tag::Int(self.radius));
        d.insert("lolipickaxe:guard".into(),Tag::Int(self.guard as i32));
        d.insert("lolipickaxe:furnace".into(),Tag::Int(self.furnace as i32));
        d.insert("lolipickaxe:collect".into(),Tag::Int(self.collect as i32));
        d.insert("lolipickaxe:dry".into(),Tag::Int(self.dry as i32));
        d.insert("lolipickaxe:counter".into(),Tag::Int(self.counter as i32));
        d.insert("lolipickaxe:range".into(),Tag::Int(self.guard_range));
        stack.apply_components(&[("minecraft:custom_data".into(),Tag::Compound(d))].into()).is_ok()
    }
    pub fn label(self) -> Text {
        let n = Text::literal((self.radius*2+1).to_string());
        let state = Text::translate(if self.guard {"loli.on"} else {"loli.off"},vec![]);
        Text::translate("loli.mode",vec![n.clone(),n.clone(),n,state])
    }
}

pub fn activate(side: HostSide, uuid: u128, hand: Hand, block: bool, tool: &ItemStack) -> Option<InteractionResult> {
    if hand != Hand::Main {return None}
    if let HostSide::Client(h) = &side {
        let tier = rules::tier(&tool.item().id(*h));
        if tier<2 || (block && tier<4) {return None}
    }
    let HostSide::Server(h) = side else {return Some(InteractionResult::Success)};
    let p = h.player(uuid)?;
    if p.game_mode(h) == Some(GameMode::Spectator) {return None}
    let mut stack = mining_tool(h,p)?;
    let id = stack.item().id(h);
    let tier = rules::tier(&id);
    let sneaking = p.entity().is_crouching(h) == Some(true);
    if tier<2 || (!sneaking && tier<5) || (block && tier<4) {return None}
    if p.item_cooldown_percent(h,&id).unwrap_or(0.) > 0. {
        return Some(InteractionResult::Consume)
    }
    let msg = if sneaking {
        let mut mode = Mode::read(&stack).limited(tier);
        if block {
            if vault::open(h,p).is_err() {
                let _ = p.action_bar(h,Text::translate("loli.refused",vec![]));
            }
            return Some(InteractionResult::Consume)
        }
        mode.radius = (mode.radius+1) % (rules::radius_limit(tier)+1);
        let l = h.living(p.entity())?;
        if !mode.save(&mut stack) || !l.set_hand_item(h,hand,Some(stack)).unwrap_or(false) {
            return Some(InteractionResult::Fail)
        }
        let _ = p.set_item_cooldown(h,&id,5);
        mode.label()
    } else {
        let _ = p.set_item_cooldown(h,&id,20);
        let count = power::sweep(h,p,rules::SWEEP);
        Text::translate("loli.hit",vec![Text::literal(count.to_string())])
    };
    if let (Some(level), Some(at)) = (p.level(h),p.entity().position(h)) {
        let _ = level.play_sound(h,"minecraft:entity.experience_orb.pickup",at,SoundSource::Players,1.,1.25);
    }
    let _ = p.action_bar(h,msg);
    Some(InteractionResult::Consume)
}

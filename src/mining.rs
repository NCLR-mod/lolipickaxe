use super::*;
use std::collections::HashSet;

pub struct Task {
    level: LevelRef,
    origin: [i32;3],
    stack: ItemStack,
    todo: Vec<[i32;3]>,
    mined: usize,
}

#[derive(Default)]
pub struct Queue {
    jobs: HashMap<u128,Task>,
    running: HashSet<u128>,
    drops: HashMap<u128,Vec<ItemStack>>,
}

impl Queue {
    pub fn forget(&mut self, uuid: u128) {
        self.jobs.remove(&uuid);
        self.running.remove(&uuid);
        self.drops.remove(&uuid);
    }
    pub fn start(&mut self, p: u128, level: LevelRef, origin: [i32;3], stack: ItemStack) {
        if self.running.contains(&p) || self.jobs.contains_key(&p) {return}
        let radius = Mode::read(&stack).radius;
        if radius == 0 {return}
        self.jobs.insert(p,Task { level,origin,stack,todo:rules::cube(origin,radius),mined:0 });
    }
    pub fn collect(&mut self, p: u128, drops: &mut Vec<ItemDrop>) {
        if self.running.contains(&p) {
            self.drops.entry(p).or_default().extend(drops.drain(..).map(|d|d.stack));
        }
    }
}

// PlayerRef::destroy_block refuses bedrock. Only substitute its missing loot
// after the server confirms that the target was removed.
pub fn bedrock(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, pos: [i32;3]) -> Option<ItemStack> {
    if p.game_mode(h) != Some(GameMode::Survival) || p.level(h) != Some(level) || held(h,p).is_none()
        || p.may_build(h) != Some(true) || p.may_interact(h,pos) != Some(true)
        || !level.is_loaded(h,pos) || level.block_state(h,pos)?.block().id(h) != rules::BEDROCK {
        return None
    }
    let stack = ItemStack::new(h.item_key(&Identifier::parse(rules::BEDROCK).ok()?)?,1)?;
    level.destroy_block(h,pos,false,None,false).ok()??;
    Some(stack)
}

pub fn deliver(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, origin: [i32;3], drops: Vec<ItemStack>) {
    if drops.is_empty() || vault::gather(h,p,&drops).is_ok() { return }
    for stack in drops {
        if p.give_stack(h,stack.clone()).is_err() {
            let _ = level.pop_resource(h,origin,stack);
        }
    }
}

pub fn run(q: &Mutex<Queue>, h: &mut dyn ServerHost, p: PlayerRef) {
    let uuid = p.uuid();
    let Some(mut job) = q.lock().unwrap().jobs.remove(&uuid) else {return};
    if p.level(h)!=Some(job.level) || p.game_mode(h)!=Some(GameMode::Survival)
        || p.may_build(h)!=Some(true) || held(h,p).as_ref()!=Some(&job.stack)
        || !p.entity().eye_position(h).is_some_and(|at| rules::inside(at,
            job.origin.map(|x| f64::from(x)+0.5),rules::SWEEP+1.)) {return}
    // Do not hold the lock while the host dispatches nested break/drop hooks.
    q.lock().unwrap().running.insert(uuid);
    let mut collected = Vec::new();
    for _ in 0..rules::BUDGET {
        let Some(pos) = job.todo.pop() else {break};
        if !job.level.is_loaded(h,pos) {continue}
        let Some(st) = job.level.block_state(h,pos) else {continue};
        let id = st.block().id(h);
        if matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"|
            "minecraft:water"|"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire")
            || h.block_entity(job.level,pos).is_some()
            || !rules::can_mine(&id,h.block_states().destroy_speed(st)) {continue}
        if id == rules::BEDROCK {
            if let Some(drop) = bedrock(h,p,job.level,pos) {
                collected.push(drop);
                job.mined += 1;
            }
        } else if p.destroy_block(h,pos,false) {job.mined += 1;}
    }
    let drops = {
        let mut state = q.lock().unwrap();
        state.running.remove(&uuid);
        state.drops.remove(&uuid).unwrap_or_default()
    };
    collected.extend(drops);
    deliver(h,p,job.level,job.origin,collected);
    if job.todo.is_empty() {
        let _ = p.action_bar(h,Text::translate("loli.mined",vec![Text::literal(job.mined.to_string())]));
    } else {
        q.lock().unwrap().jobs.insert(uuid,job);
    }
}

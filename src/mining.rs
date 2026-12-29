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

pub fn run(q: &Mutex<Queue>, h: &mut dyn ServerHost, p: PlayerRef) {
    let uuid = p.uuid();
    let Some(mut job) = q.lock().unwrap().jobs.remove(&uuid) else {return};
    if p.level(h)!=Some(job.level) || p.game_mode(h)!=Some(GameMode::Survival)
        || p.may_build(h)!=Some(true) || held(h,p).as_ref()!=Some(&job.stack)
        || !p.entity().eye_position(h).is_some_and(|at| rules::inside(at,
            job.origin.map(|x| f64::from(x)+0.5),rules::SWEEP+1.)) {return}
    // Do not hold the lock while the host dispatches nested break/drop hooks.
    q.lock().unwrap().running.insert(uuid);
    for _ in 0..rules::BUDGET {
        let Some(pos) = job.todo.pop() else {break};
        if !job.level.is_loaded(h,pos) {continue}
        let Some(st) = job.level.block_state(h,pos) else {continue};
        let id = st.block().id(h);
        if matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"|
            "minecraft:water"|"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire")
            || h.block_entity(job.level,pos).is_some()
            || !h.block_states().destroy_speed(st).is_some_and(|v|v>0. && v.is_finite()) {continue}
        if p.destroy_block(h,pos,false) {job.mined += 1;}
    }
    let drops = {
        let mut state = q.lock().unwrap();
        state.running.remove(&uuid);
        state.drops.remove(&uuid).unwrap_or_default()
    };
    if vault::gather(h,p,&drops).is_err() {
        for stack in drops {
            if p.give_stack(h,stack.clone()).is_err() {
                let _ = job.level.pop_resource(h,job.origin,stack);
            }
        }
    }
    if job.todo.is_empty() {
        let _ = p.action_bar(h,Text::translate("loli.mined",vec![Text::literal(job.mined.to_string())]));
    } else {
        q.lock().unwrap().jobs.insert(uuid,job);
    }
}

use super::*;
use std::sync::LazyLock;

const SAVE: &str = "lolipickaxe:star_vault_v1";
type ResultOf<T> = Result<T,()>;
type View = (i32, usize);
static OPEN: LazyLock<Mutex<HashMap<u128,View>>> = LazyLock::new(Default::default);

fn child(root: &Compound, name: &str) -> ResultOf<Compound> {
    match root.get(&name.into()) {
        None => Ok(Compound::default()),
        Some(Tag::Compound(d)) => Ok(d.clone()),
        _ => Err(()),
    }
}
fn read(h: &dyn Host, p: PlayerRef) -> ResultOf<Compound> {
    let root = p.persistent_data(h).ok_or(())?;
    child(&child(&root,"PlayerPersisted")?,SAVE)
}
fn save(h: &mut dyn ServerHost, p: PlayerRef, items: Compound) -> ResultOf<()> {
    let mut root = p.persistent_data(h).ok_or(())?;
    let mut saved = child(&root,"PlayerPersisted")?;
    saved.insert(SAVE.into(),Tag::Compound(items));
    root.insert("PlayerPersisted".into(),Tag::Compound(saved));
    p.set_persistent_data(h,root).map_err(|_|())
}
fn get(h: &dyn Host, items: &Compound, i: usize) -> ResultOf<Option<ItemStack>> {
    match items.get(&i.to_string().as_str().into()) {
        None => Ok(None),
        Some(Tag::Compound(nbt)) => ItemStack::from_nbt(h,nbt).map(Some).ok_or(()),
        _ => Err(()),
    }
}
fn put(h: &dyn Host, items: &mut Compound, i: usize, stack: Option<ItemStack>) -> ResultOf<()> {
    let key = i.to_string();
    if let Some(s) = stack {
        let n = s.to_nbt(h).ok_or(())?;
        if format!("{n:?}").len() > 32768 {return Err(())}
        items.insert(key.as_str().into(),Tag::Compound(n));
    } else {
        items.remove(&key.as_str().into());
    }
    Ok(())
}

// Work on an uncommitted copy. Only report success after the entire batch fits.
fn deposit(h: &dyn Host, items: &mut Compound, stack: &ItemStack, start: usize) -> ResultOf<()> {
    if rules::tier(&stack.item().id(h))>0 {return Err(())}
    let max = h.max_stack_size(stack.item()).filter(|n|*n>0).ok_or(())?;
    let mut left = stack.count();
    let mut empty = None;
    for offset in 0..rules::CAPACITY {
        let i = (start+offset)%rules::CAPACITY;
        let Some(mut old) = get(h,items,i)? else {
            empty = Some(i);
            break
        };
        if !old.is_stackable_with(stack) || old.count()>=max {continue}
        let moved = (max-old.count()).min(left);
        old.grow(moved).map_err(|_|())?;
        put(h,items,i,Some(old))?;
        left -= moved;
        if left==0 {return Ok(())}
    }
    let mut extra = stack.clone();
    if left>max {return Err(())}
    extra.set_count(left).map_err(|_|())?;
    put(h,items,empty.ok_or(())?,Some(extra))
}

pub fn gather(h: &mut dyn ServerHost, p: PlayerRef, drops: &[ItemStack]) -> ResultOf<()> {
    if drops.is_empty() {return Ok(())}
    if OPEN.lock().unwrap().contains_key(&p.uuid()) {return Err(())}
    // Take one snapshot, then walk occupied slots only once for the whole batch.
    // No player data is written until every stack has a destination.
    let mut root = p.persistent_data(h).ok_or(())?;
    let take = |data: &mut Compound, key: &str| match data.remove(&key.into()) {
        Some(Tag::Compound(value)) => Ok(value),
        None => Ok(Compound::default()),
        _ => Err(()),
    };
    let mut saved = take(&mut root,"PlayerPersisted")?;
    let mut items = take(&mut saved,SAVE)?;
    let mut pending: Vec<(&ItemStack,u32,u32)> = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for stack in drops {
        if let Some((_,count,_)) = pending.iter_mut().find(|(s,_,_)|s.is_stackable_with(stack)) {
            *count = count.checked_add(stack.count()).ok_or(())?;
        } else {
            let id = stack.item().id(h);
            if rules::tier(&id)>0 {return Err(())}
            ids.insert(id);
            let limit = h.max_stack_size(stack.item()).filter(|v|*v>0).ok_or(())?;
            pending.push((stack,stack.count(),limit));
        }
    }
    let mut empty = Vec::new();
    for i in 0..rules::CAPACITY {
        // Skip unrelated slots before decoding their components through the host.
        if let Some(Tag::Compound(nbt)) = items.get(&i.to_string().as_str().into())
            && let Some(Tag::String(name)) = nbt.get(&"id".into())
            && !ids.contains::<str>(&name.to_string_lossy()) {continue}
        let Some(mut old) = get(h,&items,i)? else {
            empty.push(i);
            if pending.iter().map(|(_,count,max)|count.div_ceil(*max) as usize).sum::<usize>() <= empty.len() {
                break
            }
            continue
        };
        let Some((_,count,max)) = pending.iter_mut().find(|(stack,left,limit)|
            *left>0 && old.count()<*limit && old.is_stackable_with(stack)) else {continue};
        let moved = (*max-old.count()).min(*count);
        old.grow(moved).map_err(|_|())?;
        put(h,&mut items,i,Some(old))?;
        *count -= moved;
        if pending.iter().all(|(_,n,_)|*n==0) {break}
    }
    let mut free = empty.into_iter();
    for (stack,mut count,max) in pending {
        while count>0 {
            let mut extra = stack.clone();
            let amount = max.min(count);
            extra.set_count(amount).map_err(|_|())?;
            put(h,&mut items,free.next().ok_or(())?,Some(extra))?;
            count -= amount;
        }
    }
    saved.insert(SAVE.into(),Tag::Compound(items));
    root.insert("PlayerPersisted".into(),Tag::Compound(saved));
    p.set_persistent_data(h,root).map_err(|_|())
}

fn button(h: &dyn Host, id: &str, key: &str) -> Option<ItemStack> {
    let mut s = ItemStack::new(h.item_key(&Identifier::parse(id).ok()?)?,1)?;
    let name = [("translate".into(),Tag::String(key.into()))].into();
    let _ = s.apply_components(&[("minecraft:item_name".into(),Tag::Compound(name))].into());
    Some(s)
}

fn show(h: &mut dyn ServerHost, p: PlayerRef, page: usize, window: Option<i32>) -> ResultOf<()> {
    let tool = mining_tool(h,p).ok_or(())?;
    let tier = rules::tier(&tool.item().id(h));
    if tier<4 {return Err(())}
    let mode = Mode::read(&tool).limited(tier);
    let items = read(h,p)?;
    let mut grid = vec![None;54];
    for (i,icon) in grid[..rules::PAGE].iter_mut().enumerate() {
        *icon = get(h,&items,page*rules::PAGE+i)?;
    }
    if page>0 {grid[45]=button(h,"minecraft:arrow","loli.prev");}
    if page>9 {grid[46]=button(h,"minecraft:spectral_arrow","loli.back10");}
    grid[47]=button(h,"minecraft:furnace",if mode.furnace {"loli.hot"} else {"loli.cold"});
    grid[48]=button(h,"minecraft:hopper",if mode.collect {"loli.store"} else {"loli.scatter"});
    grid[50]=button(h,"minecraft:water_bucket",if mode.dry {"loli.dry"} else {"loli.wet"});
    grid[51]=button(h,"minecraft:shield",if mode.counter {"loli.counter"} else {"loli.peace"});
    grid[49]=button(h,if mode.guard {"minecraft:lime_dye"} else {"minecraft:gray_dye"},
        if mode.guard {"loli.disable"} else {"loli.enable"});
    if tier<5 {grid[49]=None; grid[51]=None;}
    if page+10<rules::PAGES {grid[52]=button(h,"minecraft:spectral_arrow","loli.next10");}
    if page+1<rules::PAGES {grid[53]=button(h,"minecraft:arrow","loli.next");}
    let title = Text::translate("loli.vault",vec![Text::literal((page+1).to_string())]);
    let id = if let Some(w)=window {
        h.menu_set_items(p.uuid(),w,grid).map_err(|_|())?;
        w
    } else {
        h.open_menu(p.uuid(),6,title,grid,MenuReplace::InPlace).map_err(|_|())?.ok_or(())?
    };
    OPEN.lock().unwrap().insert(p.uuid(),(id,page));
    Ok(())
}

pub fn open(h: &mut dyn ServerHost, p: PlayerRef) -> ResultOf<()> {
    show(h,p,0,None)
}
pub fn close(uuid: u128, window: Option<i32>) {
    let mut active = OPEN.lock().unwrap();
    if active.get(&uuid).is_some_and(|v|window.is_none_or(|w|w==v.0)) {active.remove(&uuid);}
}

pub fn click(h: &mut dyn ServerHost, e: &MenuClickedEvent) {
    let Some((window,page)) = OPEN.lock().unwrap().get(&e.uuid).copied() else {return};
    if window!=e.window || h.menu(e.uuid,window).is_none() {return}
    let Some(p) = h.player(e.uuid) else {return};
    let Some(mut tool) = mining_tool(h,p) else {h.close_menu(e.uuid);return};
    let tier = rules::tier(&tool.item().id(h));
    if tier<4 || (tier==4 && matches!(e.slot,49|51)) {h.close_menu(e.uuid);return}
    if !matches!(e.mode,0|1) || !matches!(e.button,0|1)
        || !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure|GameMode::Creative)) {return}
    if let Some(next) = rules::turn_page(page,e.slot) {
        if show(h,p,next,None).is_err() {h.close_menu(e.uuid);}
        return
    }
    if e.mode==1 && let Some(slot) = rules::inventory(e.slot) {
        let Some((_,sample)) = p.inventory_slots(h).unwrap_or_default().into_iter()
            .find(|(i,_)|*i==slot) else {return};
        let id = sample.item().id(h);
        let label = match control::toggle_filter(&mut tool,&id) {
            Some(excluded) if h.living(p.entity()).is_some_and(|l|
                l.set_hand_item(h,Hand::Main,Some(tool)).unwrap_or(false)) => {
                Text::translate(if excluded {"loli.exclude"} else {"loli.include"},vec![Text::literal(id)])
            }
            _ => Text::translate("loli.refused",vec![]),
        };
        let _ = p.action_bar(h,label);
        return
    }
    if (47..=51).contains(&e.slot) {
        let mut mode = Mode::read(&tool);
        match e.slot {
            47 => mode.furnace = !mode.furnace,
            48 => mode.collect = !mode.collect,
            49 if e.button==1 => mode.guard_range = (mode.guard_range+1)%11,
            49 => mode.guard = !mode.guard,
            50 => mode.dry = !mode.dry,
            51 => mode.counter = !mode.counter,
            _ => return,
        }
        if mode.save(&mut tool) {
            if let Some(l)=h.living(p.entity()) {let _=l.set_hand_item(h,Hand::Main,Some(tool));}
            if e.slot==49 {
                let _=p.action_bar(h,Text::translate("loli.range",vec![Text::literal(mode.guard_range.to_string())]));
            }
        }
    } else if (0..45).contains(&e.slot) || rules::inventory(e.slot).is_some() {
        let committed = h.transaction(|h,_| {
            let mut items = read(h,p)?;
            if let Some(slot) = rules::inventory(e.slot) {
                let (_,stack) = p.inventory_slots(h).ok_or(())?.into_iter()
                    .find(|(i,_)|*i==slot).ok_or(())?;
                let mut moved = stack.clone();
                if e.button==1 {moved.set_count(1).map_err(|_|())?;}
                deposit(h,&mut items,&moved,page*rules::PAGE)?;
                p.set_inventory_slot(h,slot,stack.shrink(moved.count())).map_err(|_|())?;
            } else {
                let i = page*rules::PAGE+e.slot as usize;
                let stack = get(h,&items,i)?.ok_or(())?;
                let mut moved = stack.clone();
                if e.button==1 {moved.set_count(1).map_err(|_|())?;}
                put(h,&mut items,i,stack.shrink(moved.count()))?;
                p.give_stack(h,moved).map_err(|_|())?;
            }
            save(h,p,items)
        });
        if committed.is_err() {let _=p.action_bar(h,Text::translate("loli.refused",vec![]));}
    }
    if show(h,p,page,Some(window)).is_err() {h.close_menu(e.uuid);}
}

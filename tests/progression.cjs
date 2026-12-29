const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const root = path.resolve(__dirname, '..');
const json = file => JSON.parse(fs.readFileSync(path.join(root, file), 'utf8'));
const data = 'data/lolipickaxe';
const assets = 'assets/lolipickaxe';
const order = ['starter_pickaxe', 'emerald_pickaxe', 'inferno_pickaxe', 'astral_pickaxe', 'loli_pickaxe'];
const ids = order.map(name => 'lolipickaxe:' + name);
assert.deepEqual(json(data+'/horizon/creative_tab/main.json').items, ids);
assert.equal(fs.readdirSync(path.join(root,data,'recipe')).filter(n=>n.endsWith('.json')).length,5);
for (const [index, name] of order.entries()) {
    const recipe = json(data+'/recipe/'+name+'.json');
    assert.equal(recipe.type, 'minecraft:crafting_shaped');
    assert.deepEqual(recipe.result, {id:ids[index],count:1});
    assert.equal(recipe.pattern.length,3);
    const cells = recipe.pattern.flatMap(row=>{
        assert.equal(row.length,3);
        return [...row].map(key=>key===' '?null:recipe.key[key]);
    });
    assert(!cells.includes(undefined));
    assert.equal(cells[4], index ? ids[index-1] : 'minecraft:iron_pickaxe');
    assert.deepEqual(cells.filter(id=>id?.startsWith('lolipickaxe:')), index?[ids[index-1]]:[]);
    const spec = json(data+'/horizon/item/'+name+'.json');
    assert.equal(spec.max_stack_size,1);
    assert.equal(!!spec.components['minecraft:unbreakable'],index>=2);
    assert.equal(spec.components['minecraft:enchantments']?.['minecraft:fortune']??0,[0,1,2,3,32][index]);
    const model = json(assets+'/items/'+name+'.json').model.model.split(':')[1];
    const tex = json(assets+'/models/'+model+'.json').textures.layer0.split(':')[1];
    assert(fs.existsSync(path.join(root,assets,'textures',tex+'.png')));
    for (const code of ['en_us','zh_cn']) {
        const lang=json(assets+'/lang/'+code+'.json');
        assert(lang['item.lolipickaxe.'+name] && lang['loli.stage'+(index+1)]);
        if(index<4) assert(lang['loli.next_tier'+(index+1)]);
    }
}
console.log('PASS: five linked recipes, one previous pick per upgrade, creative order, durability, fortune, models and translations');
const crypto = require('node:crypto');
for (const name of order.slice(0,4)) {
    const file = path.join(root,assets,'textures/item/'+name+'.png');
    assert.equal(crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex'),
        '7873ceef555488d5ea08b54ecd29dc05d96a55a918f915d1011bfa14d0aa1e82');
    assert.equal(json(assets+'/models/item/'+name+'.json').parent,'minecraft:item/generated');
}
console.log('PASS: all four lower tiers match the reference PNG and flat item model');

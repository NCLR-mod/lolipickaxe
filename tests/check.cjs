const fs = require('node:fs');
const mod = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const status = new WebAssembly.Instance(mod,{}).exports.verify();
if (status) throw new Error('Logic test failed: ' + status);
console.log('PASS: mining size/uniqueness/bounds, target protections, sphere ranges, smelting');

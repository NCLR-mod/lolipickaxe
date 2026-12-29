// Original 24px item sprite. Draw a separate 128px inventory tile from the same palette.
// Retained for reproducing the old art only. Do not overwrite the release textures.
if (!process.argv.includes('--legacy-art')) throw new Error('Use --legacy-art only for the 0.1.0 artwork');
const fs=require('node:fs'),z=require('node:zlib'),path=require('node:path');
const palette={k:'251437',v:'563781',i:'9062ed',p:'ee77d2',l:'ffb5ee',w:'fffbed',a:'8ef8ff',c:'2bbbdc',b:'3568ad',y:'ffe497',g:'df8733',r:'8d3b52'};
const pixels=new Map();
function dot(x,y,s){pixels.set(x+','+y,s)}
function stamp(x,y,rows){rows.forEach((s,j)=>[...s].forEach((c,i)=>{if(c!=='.')dot(x+i,y+j,c)}))}
for(let i=0;i<14;i++){
 let x=3+i,y=20-i;
 dot(x-1,y,'k'); dot(x,y+1,'k'); dot(x+1,y+1,'k'); dot(x+1,y,'v'); dot(x,y,i%4===1?'y':'i'); dot(x,y-1,'k');
}
stamp(1,17,['...kk..','..kgyk.','.kywgk.','kypprk.','kglpk..','krgk...','.kk....']);
stamp(3,0,['...........kk.......','..........kygk......','.....kkkkkywwgk.....','...kkwaaaakygkk.....','..kwaacccckkkigk....','.kwccbbvviipplygk...','kacbkkkkiylwwpygkkkk','kbkk...kpgwawgywack.','kk.....kiglpgykacak.','.......kgyggvkkbcak.','......kygkvkk.kvcak.','.......kkk....kvcak.','..............kbcak.','..............kbck..','..............kck...','..............kk....']);
stamp(5,9,['..a..','.awa.','aawaa','.awa.','..a..']);
stamp(13,15,['.p.','pwp','.p.']);stamp(21,2,['.y.','ywy','.y.']);
function word(v){let b=Buffer.alloc(4);b.writeUInt32BE(v>>>0);return b}
function chunk(t,b){let d=Buffer.concat([Buffer.from(t),b]);let c=-1;for(let n of d){c^=n;for(let i=0;i<8;i++)c=(c>>>1)^((c&1)?0xedb88320:0)}return Buffer.concat([word(b.length),d,word(~c)])}
function png(size,file){
 let rows=[];for(let y=0;y<size;y++){let row=Buffer.alloc(1+size*4);
 for(let x=0;x<size;x++){let u=size===24?x:Math.floor((x-4)/5),v=size===24?y:Math.floor((y-4)/5);
 let col=palette[pixels.get(u+','+v)];
 if(!col&&size===128){let d=Math.hypot(x-63.5,y-63.5);col=d>61?'130f29':d>59?'9677f8':d>56?'402559':d<39?'392462':'231942'}
 if(col)row.writeUInt32BE(parseInt(col+'ff',16),1+4*x)}
 rows.push(row)}
 const data=Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',Buffer.concat([word(size),word(size),Buffer.from([8,6,0,0,0])])),chunk('IDAT',z.deflateSync(Buffer.concat(rows))),chunk('IEND',Buffer.alloc(0))]);
 let dest=path.join(__dirname,file);fs.mkdirSync(path.dirname(dest),{recursive:true});fs.writeFileSync(dest,data)
}
png(24,'assets/lolipickaxe/textures/item/loli_pickaxe.png');png(128,'icon.png');

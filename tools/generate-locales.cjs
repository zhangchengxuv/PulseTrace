// Build-time generation only; no Node.js runtime is shipped or required.
const fs=require('fs'),path=require('path');
const root=path.resolve(__dirname,'..'),dir=path.join(root,'web/desktop/locales');
const catalogs=Object.fromEntries(['zh-CN','en-US'].map(language=>[language,JSON.parse(fs.readFileSync(path.join(dir,language+'.json'),'utf8'))]));
if(JSON.stringify(Object.keys(catalogs['zh-CN']).sort())!==JSON.stringify(Object.keys(catalogs['en-US']).sort()))throw Error('Locale keys differ');
for(const [language,values]of Object.entries(catalogs))for(const [key,value]of Object.entries(values)){if(!value||typeof value!=='string')throw Error('Empty translation '+language+':'+key);const placeholders=s=>(s.match(/\{[\w]+\}/g)||[]).sort().join();if(placeholders(value)!==placeholders(catalogs['en-US'][key]))throw Error('Placeholder mismatch '+key);}
function write(file,text){if(!fs.existsSync(file)||fs.readFileSync(file,'utf8')!==text)fs.writeFileSync(file,text);}
write(path.join(root,'web/desktop/locales.js'),'globalThis.PulseLocales='+JSON.stringify(catalogs)+';\n');
console.log(Object.keys(catalogs['en-US']).length+' bilingual resources generated');

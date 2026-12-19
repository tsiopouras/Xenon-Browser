// Drive Xenon's UI page via CDP: node drive.js '<json steps>'
// steps: [["type","text"],["key","Enter"],["click","#sel"],["eval","js"],["wait",ms],["shot","file"]]
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.connectOverCDP('http://127.0.0.1:9222');
  const find = () => b.contexts().flatMap(c => c.pages()).find(p => p.url() === 'xenon://ui/');
  const p = find();
  for (const [op, arg] of JSON.parse(process.argv[2])) {
    if (op === 'type') await p.keyboard.type(arg, {delay: 25});
    if (op === 'key') await p.keyboard.press(arg);
    if (op === 'click') await p.click(arg);
    if (op === 'focus') await p.focus(arg);
    if (op === 'wait') await new Promise(r => setTimeout(r, arg));
    if (op === 'eval') console.log(JSON.stringify(await p.evaluate(arg)));
    if (op === 'pages') console.log(b.contexts().flatMap(c => c.pages()).map(x => x.url()).join(' | '));
  }
  process.exit(0);
})().catch(e => { console.error('ERR', e.message); process.exit(1); });

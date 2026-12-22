// Which language is this page in? The `lang` attribute, unless the text itself clearly says otherwise. Runs in the page
// once after it has loaded, on at most 3000 characters.
tell => {
  const WORDS = {
    en: 'the and of to is that with for was are this from', de: 'der die und das nicht ist mit den ein auch sich von',
    fr: 'les des est une dans pour que qui pas sur avec du', es: 'los las una con por para del que como más pero el',
    it: 'che per una con non sono della il gli anche più di', pt: 'não uma com para os que dos mais como em ao são',
    nl: 'het een van en dat niet zijn voor met ook aan de', sv: 'och att det som är på för inte av med har till',
    da: 'og det at er på til ikke af med har der blev', nb: 'og det er på til ikke av med har som ble å',
    pl: 'nie się jest na że do jak przez oraz dla jego są', cs: 'že je na se jsou které pro jako by ale při také',
    ro: 'și în care pentru este sunt cu din mai nu la pe', hu: 'és hogy nem egy az meg van csak már volt mint ezt',
    tr: 've bir bu için ile olarak daha çok gibi olan ancak ne', fi: 'ja on ei se että oli mutta kun ovat myös hän joka',
  };
  const SCRIPTS = [['Greek', 'el'], ['Cyrillic', 'ru bg uk be sr hbs mk'], ['Arabic', 'ar fa ur ug'], ['Hebrew', 'he iw'], ['Hangul', 'ko'], ['Thai', 'th'], ['Devanagari', 'hi mr'],
    ['Bengali', 'bn'], ['Gujarati', 'gu'], ['Kannada', 'kn'], ['Malayalam', 'ml'], ['Tamil', 'ta'], ['Telugu', 'te'], ['Han}\\p{sc=Hiragana}\\p{sc=Katakana', 'zh ja']];
  const guess = (text, said) => {
    const letters = text.match(/\p{L}/gu)?.length || 0, base = said.split(/[-_]/)[0];
    if (letters < 80) return said;
    for (const [script, langs] of SCRIPTS) {
      if ((text.match(new RegExp(`[\\p{sc=${script}}]`, 'gu'))?.length || 0) < letters / 2) continue;
      if (langs.split(' ').includes(base)) return said;
      if (script === 'Cyrillic') return /[їєґ]/i.test(text) ? 'uk' : /ў/i.test(text) ? 'be' : /[ыэё]/i.test(text) ? 'ru' : 'bg';
      if (script === 'Arabic') return /[ٹڈے]/.test(text) ? 'ur' : /[پچژگ]/.test(text) ? 'fa' : 'ar';
      if (langs === 'zh ja') return /[ぁ-ヿ]/.test(text) ? 'ja' : 'zh';
      return langs.split(' ')[0];
    }
    const count = new Map();
    for (const w of text.toLowerCase().match(/\p{L}+/gu)) count.set(w, (count.get(w) || 0) + 1);
    const score = Object.entries(WORDS).map(([l, ws]) => [l, ws.split(' ').reduce((n, w) => n + (count.get(w) || 0), 0)]).sort((a, b) => b[1] - a[1]);
    const own = score.find(s => s[0] === base)?.[1] ?? 0;
    return score[0][1] >= 6 && score[0][1] > 1.4 * Math.max(own, base ? 0 : score[1][1]) ? score[0][0] : said;
  };
  const look = () => {
    const said = (document.documentElement.lang || document.querySelector('meta[http-equiv="content-language" i]')?.content || '').trim().toLowerCase();
    let text = '';
    if (document.body) {
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, n => n.data.trim().length > 20 && !n.parentElement.closest('script,style,noscript,template,code,pre,textarea') ? 1 : 2);
      while (text.length < 3000 && walk.nextNode()) text += ' ' + walk.currentNode.data.slice(0, 600);
    }
    tell(JSON.stringify({op: 'lang', lang: guess(text, said)}));
  };
  const soon = () => requestIdleCallback(look, {timeout: 2000});
  addEventListener('DOMContentLoaded', soon, {once: true});
  addEventListener('pageshow', e => { if (e.persisted) soon(); });
}

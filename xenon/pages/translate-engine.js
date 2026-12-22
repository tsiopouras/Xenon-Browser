// The translator: Mozilla's Bergamot engine in Xenon's own hidden page (xenon://translate/), in its own process. It has
// no way to the network or to Xenon's API: it reads the engine and language packs from Xenon and answers messages.
(tell) => {
  const say = o => tell(JSON.stringify(o));
  const file = async path => { const r = await fetch(path); if (!r.ok) throw new Error(await r.text()); return r; };
  let engine, service, last = Promise.resolve();
  const models = new Map();
  const start = async () => {
    const wasmBinary = await (await file('/engine.wasm')).arrayBuffer();
    const module = await new Promise((ok, fail) => {
      const m = loadBergamot({INITIAL_MEMORY: 41943040, wasmBinary, print() {}, onAbort: () => fail(new Error('The translator could not start.')), onRuntimeInitialized: () => setTimeout(() => ok(m)) });
    });
    service = new module.BlockingService({cacheSize: 0});
    return module;
  };
  // The settings Firefox uses.
  const CONFIG = ['beam-size: 1', 'normalize: 1.0', 'word-penalty: 0', 'max-length-break: 128', 'mini-batch-words: 1024', 'workspace: 128', 'max-length-factor: 2.0', 'skip-cost: true',
    'cpu-threads: 0', 'quiet: true', 'quiet-translation: true', 'gemm-precision: int8shiftAlphaAll', 'alignment: soft', ''].join('\n');
  const load = async pack => {
    const memory = {};
    for (const [kind, name] of pack.files) {
      const bytes = new Uint8Array(await new Response((await file(`/pack/${pack.pair}/${name}`)).body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());
      memory[kind] = new engine.AlignedMemory(bytes.length, kind === 'model' ? 256 : 64);
      memory[kind].getByteArrayView().set(bytes);
    }
    const vocabs = new engine.AlignedMemoryList();
    for (const kind of ['vocab', 'srcVocab', 'trgVocab']) if (memory[kind]) vocabs.push_back(memory[kind]);
    const [from, to] = pack.pair.replaceAll('_', '-').split(/-(?=en$)|(?<=^en)-/);
    return new engine.TranslationModel(from, to, CONFIG, memory.model, memory.lexicalShortlist, vocabs, null);
  };
  const translate = async ({key, packs, texts}) => {
    try {
      engine ??= await start();
      const chain = [];
      for (const p of packs) {
        if (!models.has(p.pair)) models.set(p.pair, await load(p));
        chain.push(models.get(p.pair));
      }
      const input = new engine.VectorString(), options = new engine.VectorResponseOptions();
      for (const t of texts) { input.push_back(t); options.push_back({qualityScores: false, alignment: true, html: true}); }
      const out = chain.length > 1 ? service.translateViaPivoting(chain[0], chain[1], input, options) : service.translate(chain[0], input, options);
      const result = texts.map((_, i) => out.get(i).getTranslatedText());
      for (const o of [input, options, out]) o.delete();
      say({op: 'done', key, texts: result});
    } catch (e) {
      say({op: 'done', key, error: String(e?.message ?? e)});
    }
  };
  setTimeout(() => say({op: 'ready'}));
  return text => { last = last.then(() => translate(JSON.parse(text))); };
}

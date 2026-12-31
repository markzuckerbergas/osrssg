// The sound mixer: open the page with ?mix at the end of the address. See src/view/mixer.rs.
const LABELS = {
  voices: 'Voices', music: 'Music', master: 'All other sounds',
  chop: 'Axe on tree', pick: 'Pickaxe on rock', anvil: 'Hammer on anvil', punch: 'Punch', slash: 'Sword hit',
  miss: 'Miss', fall: 'Animal falls', timber: 'Tree falls', item: 'Item into the bag', bite: 'Eating', bank: 'Bank chest',
  growl: 'Wolf growl', moo: 'Cow', step: 'Footstep', level: 'Level up', down: 'Knocked out', ignite: 'Furnace lights',
  click: 'Button click', fire: 'Fire', sizzle: 'Meat cooking', furnace: 'Furnace burning', birds: 'Birds', wind: 'Wind',
};
const key = (name) => 'osrssg.' + name;
const read = (name) => { try { return JSON.parse(localStorage.getItem(key(name))); } catch { return null; } };
const MOST = 1.5;

// The game sends everything to the context's destination; listen in there.
const taps = new Map();
const connect = AudioNode.prototype.connect;
AudioNode.prototype.connect = function (to, ...rest) {
  if (to instanceof AudioDestinationNode) {
    if (!taps.has(this.context)) taps.set(this.context, new AnalyserNode(this.context, { fftSize: 4096 }));
    connect.call(this, taps.get(this.context));
  }
  return connect.call(this, to, ...rest);
};

// Volumes that differ from the game's own survive a reload; everything else starts anew.
const volumes = { ...read('mix')?.mine };
const hold = new Set();
let play = null, solo = null, sounds = [];
const own = (name) => sounds.find((s) => s[0] === name)[1];
const value = (name) => volumes[name] ?? own(name);
function send() {
  const sent = { ...volumes };
  if (solo) for (const [name] of sounds) if (name !== solo && name !== 'master') sent[name] = 0;
  localStorage.setItem(key('mix'), JSON.stringify({ volumes: sent, mine: volumes, hold: [...hold], play }));
}
localStorage.removeItem(key('mixer'));
localStorage.removeItem(key('heard'));
send();

const el = (tag, props = {}, ...children) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
};
document.head.append(el('style', { textContent: `
  #mixer { position: fixed; inset: 0 0 0 auto; width: 360px; box-sizing: border-box; padding: 10px 12px; overflow-y: auto;
    background: #221f1c; color: #eee; font: 13px system-ui, sans-serif; }
  #mixer h1 { font-size: 16px; margin: 0; flex: 1; }
  #mixer h2 { font-size: 12px; margin: 12px 0 2px; color: #d8b45a; }
  #mixer p { margin: 6px 0; color: #bbb; }
  #mixer .line { display: flex; gap: 6px; align-items: center; }
  #mixer .row { display: grid; grid-template-columns: 112px 1fr 34px 44px 40px; gap: 6px; align-items: center; padding: 2px 4px; border-radius: 4px; }
  #mixer .row.heard { background: #5a4a22; }
  #mixer .row.changed output { color: #ffd45a; font-weight: 600; }
  #mixer input { width: 100%; min-width: 0; accent-color: #c8a24a; }
  #mixer output { text-align: right; font-variant-numeric: tabular-nums; }
  #mixer button { font: inherit; padding: 2px 6px; color: #eee; background: #3a3530; border: 1px solid #5a524a; border-radius: 4px; cursor: pointer; }
  #mixer button.on { background: #c8a24a; color: #111; }
  #mixer .meter { height: 10px; background: #111; margin: 8px 0 2px; }
  #mixer .meter div { height: 100%; width: 0; background: #6fae4a; }
  #mixer textarea { width: 100%; height: 90px; box-sizing: border-box; margin-top: 6px; background: #111; color: #eee; border: 1px solid #5a524a; }
  #mixer.closed { inset: auto 0 0 auto; width: auto; }
  #mixer.closed > :not(.line) { display: none; }
` }));

const rows = new Map();
const list = el('div', { textContent: 'Waiting for the game' });
const level = el('div'), loud = el('p');
const copied = el('textarea', { readOnly: true, hidden: true });
const copy = el('button', { textContent: 'Copy my values' }), reset = el('button', { textContent: 'Reset all' });
const fold = el('button', { textContent: 'Hide' });
const panel = el('div', { id: 'mixer' },
  el('div', { className: 'line' }, el('h1', { textContent: 'Sound mixer' }), fold),
  el('p', { textContent: 'Start the game and keep its sound on. A line lights up when its sound plays. Double-click a slider to undo it.' }),
  el('div', { className: 'meter' }, level), loud,
  el('div', { className: 'line' }, copy, reset), copied, list);
document.body.append(panel);
// Typing and arrow keys in here are not for the game.
for (const type of ['keydown', 'keyup']) panel.addEventListener(type, (e) => e.stopPropagation());

const stage = document.getElementById('stage');
function layout() {
  const closed = panel.classList.contains('closed');
  stage.style.right = closed ? '0' : '360px';
  fold.textContent = closed ? 'Show' : 'Hide';
}
fold.onclick = () => { panel.classList.toggle('closed'); layout(); };
layout();

function show(name) {
  const { row, slider, number, soloed, player } = rows.get(name);
  slider.value = value(name);
  number.textContent = value(name).toFixed(2);
  row.classList.toggle('changed', name in volumes);
  soloed?.classList.toggle('on', solo === name);
  player?.classList.toggle('on', hold.has(name));
}
const update = () => { rows.forEach((_, name) => show(name)); send(); };

function add(name, endless) {
  const slider = el('input', { type: 'range', min: 0, max: MOST, step: 0.01 });
  const number = el('output');
  const row = el('div', { className: 'row' }, el('span', { textContent: LABELS[name] ?? name }), slider, number);
  const parts = { row, slider, number };
  slider.setAttribute('aria-label', LABELS[name] ?? name);
  slider.oninput = () => {
    volumes[name] = Number(slider.value);
    if (Math.abs(volumes[name] - own(name)) < 0.005) delete volumes[name];
    update();
  };
  slider.ondblclick = () => { delete volumes[name]; update(); };
  if (name !== 'master') {
    parts.player = el('button', { textContent: endless ? 'Hold' : 'Play' });
    parts.player.onclick = () => {
      if (!endless) play = [name, Date.now()];
      else if (!hold.delete(name)) hold.add(name);
      update();
    };
    parts.soloed = el('button', { textContent: 'Solo' });
    parts.soloed.onclick = () => { solo = solo === name ? null : name; update(); };
    row.append(parts.player, parts.soloed);
  }
  rows.set(name, parts);
  list.append(row);
}

reset.onclick = () => {
  for (const name in volumes) delete volumes[name];
  solo = null; hold.clear(); update();
};
copy.onclick = async () => {
  const changed = sounds.filter(([name]) => name in volumes);
  const text = changed.length
    ? 'Sound values:\n' + changed.map(([name, was]) => `${name} ${value(name).toFixed(2)} (was ${was.toFixed(2)})`).join('\n')
    : 'Sound values: nothing changed';
  Object.assign(copied, { value: text, hidden: false });
  copied.select();
  const ok = await navigator.clipboard?.writeText(text).then(() => true, () => false);
  copy.textContent = ok ? 'Copied' : 'Copy the text below';
  setTimeout(() => (copy.textContent = 'Copy my values'), 1500);
};

const waiting = setInterval(() => {
  const offered = read('mixer');
  if (!offered) return;
  clearInterval(waiting);
  sounds = offered;
  for (const name in volumes) if (!sounds.some((s) => s[0] === name)) delete volumes[name];
  list.textContent = '';
  const group = (title, those) => {
    list.append(el('h2', { textContent: title }));
    for (const [name, , endless] of those) add(name, endless);
  };
  const whole = ['voices', 'music', 'master'];
  group('Overall', sounds.filter((s) => whole.includes(s[0])));
  group('Once', sounds.filter((s) => !whole.includes(s[0]) && !s[2]));
  group('Background', sounds.filter((s) => !whole.includes(s[0]) && s[2]));
  update();
}, 100);

let before = {};
setInterval(() => {
  const heard = read('heard') ?? {};
  for (const name in heard) {
    if (heard[name] === before[name] || !rows.has(name)) continue;
    const { row } = rows.get(name);
    row.classList.add('heard');
    clearTimeout(row.timer);
    row.timer = setTimeout(() => row.classList.remove('heard'), 350);
  }
  before = heard;
}, 80);

const wave = new Float32Array(4096);
let highest = 0, since = 0;
setInterval(() => {
  let peak = 0;
  for (const tap of taps.values()) {
    tap.getFloatTimeDomainData(wave);
    for (const v of wave) peak = Math.max(peak, Math.abs(v));
  }
  if (peak >= highest || performance.now() - since > 3000) { highest = peak; since = performance.now(); }
  level.style.width = Math.min(100, peak * 100) + '%';
  level.style.background = highest > 0.98 ? '#d0453a' : '#6fae4a';
  loud.textContent = `Loudest just now: ${Math.round(highest * 100)} %` + (highest > 0.98 ? '. Too loud, it distorts' : '');
}, 50);

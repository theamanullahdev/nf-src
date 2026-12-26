// Names and numbers as in DESIGN.md.
const worlds = [
  ['Countryside', 9.8, 100], ['Red Desert', 9, 90], ['Sunset Beach', 9.8, 92], ['Frostbite Pass', 9.8, 66],
  ['Misty Swamp', 9.8, 78], ['Lost Jungle', 9.8, 95], ['Candy Hills', 8.8, 96], ['Haunted Hollow', 9.8, 90],
  ['Neon City', 9.8, 110], ['Mount Ember', 10.5, 100], ['The Moon', 3.4, 110], ['Red Planet', 5.6, 95],
  ['Thrill Park', 9.4, 108], ['Crystal Cave', 9.8, 88], ['Coral Deep', 5, 92], ['Sky Islands', 7, 98],
];
// Speed, grip, tank, off-road, spin.
const vehicles = [
  ['Hopper 4x4', 'Free', 13, .56, 26, 1.3, 2.6], ['Wasp 250', '2,500 coins', 16, .62, 36, .95, 3.8],
  ['Mudlark', '5,000 coins', 9.5, .82, 30, 2, 2], ['Beach Van', '8,000 coins', 13.5, .65, 24, .9, 2.1],
  ['Bramble ATV', '12,000 coins', 14.5, .76, 30, 1.5, 3.4], ['Dune Bug', '16,000 coins', 17, .7, 25, 1.6, 2.9],
  ['Old No. 9', '22,000 coins', 12.5, .62, 20, .75, 1.7], ['Flameout', '30,000 coins', 20, .76, 19, .75, 2.6],
  ['Comet RS', '45,000 coins', 21, .84, 20, .7, 2.6], ['Luna Crawler', '10 gems', 15.5, .96, 36, 1.7, 3],
  ['Big Moe', '15 gems', 14.5, .79, 19, 2.2, 2.3], ['Long Shot', '25 gems', 24, .84, 17, .65, 2.2],
  ['Gravel King', '35,000 coins', 18.5, .82, 24, 1.45, 2.8], ['Ladder 12', '50,000 coins', 14.5, .74, 26, 1, 1.8],
  ['Frost Fox', '12 gems', 17.5, .95, 30, 1.9, 3.3], ['Thumper', '20 gems', 13, 1.05, 24, 2.6, 1.9],
  ['Halo', '35 gems', 22.5, 1, 28, 3, 3.6],
];
const best = [['Speed', 24], ['Grip', 1.05], ['Fuel', 36], ['Off-road', 3], ['Spin', 3.8]];
const $ = (s, of = document) => of.querySelector(s);
const picks = (list, dir) => list.map(([n], i) =>
  `<button aria-label="${n}" aria-pressed="false"><img src="${dir}/${i}s.webp" alt="" loading="lazy"></button>`).join('');
/** Mark one thumbnail and bring it into view, without moving the page. */
const mark = (box, i) => {
  [...box.children].forEach((b, n) => b.setAttribute('aria-pressed', n === i));
  const b = box.children[i];
  box.scrollTo({ left: b.offsetLeft - box.offsetLeft - (box.clientWidth - b.clientWidth) / 2, behavior: 'smooth' });
};
const arrows = (at, move) => at.querySelectorAll('.arrows button').forEach((b, i) => b.onclick = () => move(i ? 1 : -1));

{
  const at = $('#worlds'), slides = $('.slides', at), thumbs = $('.picks', at);
  slides.innerHTML = worlds.map(([n, g, grip], i) =>
    `<figure><img src="worlds/${i}.webp" width="1600" height="800" alt="Driving in ${n}"${i ? ' loading="lazy"' : ''}>
     <figcaption><b>${n}</b><span>Gravity ${g} · Grip ${grip}%</span></figcaption></figure>`).join('');
  thumbs.innerHTML = picks(worlds, 'worlds');
  let now = 0;
  const step = () => slides.children[1].offsetLeft - slides.children[0].offsetLeft;
  const go = i => slides.scrollTo({ left: (i + worlds.length) % worlds.length * step(), behavior: 'smooth' });
  slides.addEventListener('scroll', () => {
    const end = slides.scrollLeft + slides.clientWidth >= slides.scrollWidth - 2;
    const i = end ? worlds.length - 1 : Math.round(slides.scrollLeft / step());
    if (i !== now) mark(thumbs, now = i);
  }, { passive: true });
  [...thumbs.children].forEach((b, i) => b.onclick = () => go(i));
  arrows(at, d => go(now + d));
  mark(thumbs, 0);
}
{
  const at = $('#vehicles'), thumbs = $('.picks', at), img = $('.stand img', at), stand = $('.stand', at);
  thumbs.innerHTML = picks(vehicles, 'vehicles');
  $('dl', at).innerHTML = best.map(([n]) => `<div><dt>${n}</dt><dd><i></i></dd></div>`).join('');
  let now = 0;
  const show = i => {
    now = (i + vehicles.length) % vehicles.length;
    const [name, price, ...stats] = vehicles[now];
    img.src = `vehicles/${now}.webp`;
    img.alt = name;
    img.classList.remove('drop'); void img.offsetWidth; img.classList.add('drop');
    $('h3', at).textContent = name;
    $('.price', at).textContent = price;
    at.querySelectorAll('dd i').forEach((b, n) => b.style.width = stats[n] / best[n][1] * 100 + '%');
    mark(thumbs, now);
  };
  [...thumbs.children].forEach((b, i) => b.onclick = () => show(i));
  arrows(at, d => show(now + d));
  // Swipe left for the next one.
  let from = null;
  stand.addEventListener('touchstart', e => from = e.touches[0], { passive: true });
  stand.addEventListener('touchend', e => {
    const to = e.changedTouches[0], x = to.clientX - from.clientX;
    if (Math.abs(x) > 40 && Math.abs(x) > Math.abs(to.clientY - from.clientY)) show(now + (x < 0 ? 1 : -1));
  }, { passive: true });
  show(0);
}
{
  // The menu shows which part of the page is on screen.
  const links = [...document.querySelectorAll('nav a')];
  const parts = links.map(a => $(a.hash));
  const update = () => {
    const line = innerHeight * .4;
    let i = parts.findLastIndex(p => p.getBoundingClientRect().top <= line);
    if (scrollY + innerHeight >= document.documentElement.scrollHeight - 4) i = parts.length - 1;
    links.forEach((a, n) => n === Math.max(i, 0) ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current'));
  };
  addEventListener('scroll', update, { passive: true });
  addEventListener('resize', update);
  update();
}

// Choosing and editing pictures. They are cropped and re-encoded here, so only plain JPEGs reach the profile folder.
import { el, notice, rise } from '/shared.js';
import { slider } from '/settings.js';

const [WIDTH, HEIGHT] = [1920, 1080];

export function pickImage(then) {
  const input = el('input', { type: 'file', accept: 'image/jpeg,image/png,image/webp,image/avif,image/gif,image/bmp', hidden: true });
  input.onchange = () => {
    if (input.files[0]) then(input.files[0]);
    input.remove();
  };
  input.oncancel = () => input.remove();
  document.body.append(input);
  input.click();
}

const open = (file) => createImageBitmap(file).catch(() => {
  notice('This picture cannot be opened');
  return null;
});
const jpeg = (canvas) => new Promise((done) => canvas.toBlob(done, 'image/jpeg', 0.9));
const canvasOf = (width, height) => Object.assign(document.createElement('canvas'), { width, height });

async function upload(path, canvas) {
  // Sent as plain bytes: CEF does not hand over the content of a Blob.
  const reply = await fetch(path, { method: 'POST', body: await (await jpeg(canvas)).arrayBuffer() });
  if (!reply.ok) notice('The picture could not be saved');
  return reply.ok;
}

export async function sendAvatar(file, id) {
  const image = await open(file);
  if (!image) return;
  const side = Math.min(image.width, image.height);
  const canvas = canvasOf(192, 192);
  canvas.getContext('2d').drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, 192, 192);
  await upload(`/avatar/${id}`, canvas);
}

/** Replaces `holder` with an editor. `save` gets the changed look, `cancel` nothing. */
export async function editBackground(holder, file, look, save, cancel) {
  const image = await open(file);
  if (!image) return;
  const edit = { zoom: 100, x: 0.5, y: 0.5, blur: 0, light: 100, color: 100, fade: look.fade };
  const canvas = canvasOf(WIDTH, HEIGHT);
  const ctx = canvas.getContext('2d');
  const fit = Math.max(WIDTH / image.width, HEIGHT / image.height);

  const draw = () => {
    const scale = fit * (edit.zoom / 100);
    const [w, h] = [image.width * scale, image.height * scale];
    // Blur fades out towards the edges, so it is drawn a little larger than the frame.
    const extra = edit.blur * 2;
    ctx.filter = `blur(${edit.blur}px) brightness(${edit.light}%) saturate(${edit.color}%)`;
    ctx.drawImage(image, (WIDTH - w) * edit.x - extra, (HEIGHT - h) * edit.y - extra, w + extra * 2, h + extra * 2);
    cover.style.opacity = edit.fade / 100;
  };
  let waiting = false;
  const redraw = () => {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(() => { waiting = false; draw(); });
  };
  const change = (key) => (value) => { edit[key] = value; redraw(); };

  const cover = el('i');
  const frame = el('div', { className: 'frame', tabIndex: 0 }, canvas, cover);
  frame.setAttribute('role', 'img');
  frame.setAttribute('aria-label', 'Background preview. Drag or use the arrow keys to move the picture');
  const shift = (dx, dy) => {
    const scale = fit * (edit.zoom / 100);
    const [spareX, spareY] = [image.width * scale - WIDTH, image.height * scale - HEIGHT];
    if (spareX > 1) edit.x = Math.min(1, Math.max(0, edit.x - dx / spareX));
    if (spareY > 1) edit.y = Math.min(1, Math.max(0, edit.y - dy / spareY));
    redraw();
  };
  frame.onpointerdown = (e) => frame.setPointerCapture(e.pointerId);
  frame.onpointermove = (e) => {
    if (!frame.hasPointerCapture(e.pointerId)) return;
    const ratio = WIDTH / frame.clientWidth;
    shift(e.movementX * ratio, e.movementY * ratio);
  };
  frame.onkeydown = (e) => {
    const by = { ArrowLeft: [-40, 0], ArrowRight: [40, 0], ArrowUp: [0, -40], ArrowDown: [0, 40] }[e.key];
    if (by) { e.preventDefault(); shift(...by); }
  };

  const use = el('button', { type: 'button', className: 'button primary', async onclick() {
    use.disabled = true;
    draw();
    const range = greys(canvas);
    if (await upload('/background', canvas)) save({ background: 'image', fade: edit.fade, range });
    else use.disabled = false;
  } }, 'Use as background');
  const editor = el('div', { className: 'section editor' }, el('h1', {}, 'Edit background'), frame,
    slider('Zoom', edit.zoom, 100, 200, '%', change('zoom')),
    slider('Blur', edit.blur, 0, 60, ' px', change('blur')),
    slider('Brightness', edit.light, 40, 160, '%', change('light')),
    slider('Colour', edit.color, 0, 200, '%', change('color')),
    slider('Fade', edit.fade, 0, 90, '%', change('fade')),
    el('div', { className: 'buttons' }, use, el('button', { type: 'button', className: 'button', onclick: cancel }, 'Cancel')));
  holder.replaceWith(editor);
  rise([editor]);
  draw();
}

/** The darkest and lightest area of the picture, which decides how opaque panels must be. */
function greys(canvas) {
  const small = canvasOf(32, 18);
  const ctx = small.getContext('2d');
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(canvas, 0, 0, 32, 18);
  const { data } = ctx.getImageData(0, 0, 32, 18);
  let [low, high] = [1, 0];
  for (let i = 0; i < data.length; i += 4) {
    const grey = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
    low = Math.min(low, grey);
    high = Math.max(high, grey);
  }
  return [Math.round(low * 100) / 100, Math.round(high * 100) / 100];
}

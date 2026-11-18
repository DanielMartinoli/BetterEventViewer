// Builds the website into site/_site: the home page (index.html) and the privacy policy, which
// is rendered from the repository's PRIVACY.md so the published policy is always the same text.
// No dependencies: run it with `node site/build.mjs` (GitHub Pages runs it too, see
// .github/workflows/pages.yml).
import { readFileSync, writeFileSync, mkdirSync, rmSync, cpSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(fileURLToPath(import.meta.url));
const repo = dirname(site);
const out = join(site, '_site');
const template = readFileSync(join(site, 'template.html'), 'utf8');

const escape = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function page(file, { title, description, content, name }) {
  const html = template.replace(/\{\{(\w+)\}\}/g, (_, key) => {
    const values = { title: escape(title), description: escape(description), content, page: name };
    if (!(key in values)) throw new Error(`template.html: unknown {{${key}}}`);
    return values[key];
  });
  writeFileSync(join(out, file), html);
}

// Bold, code and links: the inline Markdown PRIVACY.md uses.
function inline(text) {
  let s = escape(text);
  s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/\[([^\]]+)\]\((https:\/\/[^)\s]+)\)/g, '<a href="$2">$1</a>');
  return s;
}

// Headings, paragraphs and bulleted lists (an item continues on lines indented by two spaces).
function markdown(text) {
  const html = [];
  let paragraph = [];
  let list = null;
  const flush = () => {
    if (paragraph.length) html.push(`<p>${inline(paragraph.join(' '))}</p>`);
    paragraph = [];
    if (list) html.push(`<ul>\n${list.map((i) => `  <li>${inline(i)}</li>`).join('\n')}\n</ul>`);
    list = null;
  };
  for (const line of text.replace(/\r\n/g, '\n').split('\n')) {
    const heading = /^(#{1,3}) (.*)$/.exec(line);
    if (heading) {
      flush();
      html.push(`<h${heading[1].length}>${inline(heading[2])}</h${heading[1].length}>`);
    } else if (line.startsWith('- ')) {
      if (paragraph.length) flush();
      (list ??= []).push(line.slice(2).trim());
    } else if (list && line.startsWith('  ') && line.trim()) {
      list[list.length - 1] += ' ' + line.trim();
    } else if (!line.trim()) {
      flush();
    } else {
      if (list) flush();
      paragraph.push(line.trim());
    }
  }
  flush();
  const result = html.join('\n');
  // Anything left over is Markdown this renderer does not know: fail rather than publish it.
  const leftover = /\*\*|`|\]\(|^\s*[*+] |^\s*\d+\. |^>/m.exec(result.replace(/<code>[^<]*<\/code>/g, ''));
  if (leftover) throw new Error(`PRIVACY.md: unsupported Markdown near "${leftover[0]}"`);
  return result;
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
cpSync(join(site, 'assets'), join(out, 'assets'), { recursive: true });

// The home page: its title and description are in the comment at its top.
const index = readFileSync(join(site, 'index.html'), 'utf8');
const meta = (key) => new RegExp(`^\\s*${key}: (.*)$`, 'm').exec(index)?.[1] ?? (() => { throw new Error(`index.html: no ${key}`); })();
page('index.html', { name: 'home', title: meta('title'), description: meta('description'), content: index.replace(/^<!--[\s\S]*?-->\s*/, '') });

const privacy = readFileSync(join(repo, 'PRIVACY.md'), 'utf8');
page('privacy.html', {
  name: 'privacy',
  title: 'Privacy policy · BetterEventViewer',
  description: 'BetterEventViewer collects nothing and sends nothing on its own. What it reads, what stays on your computer, and when information leaves it.',
  content: `<article class="doc">\n${markdown(privacy)}\n</article>`,
});

// Served as plain files: no Jekyll processing on GitHub Pages.
writeFileSync(join(out, '.nojekyll'), '');
console.log(`Built ${out}`);

// Safe, zero-dependency Markdown renderer with strict HTML escaping.

export function escapeHtml(str) {
  return String(str ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function safeHref(raw) {
  const s = String(raw ?? '').trim();
  if (s.startsWith('https://') || s.startsWith('http://') || s.startsWith('/api/')) {
    return s;
  }
  return null;
}

function formatInline(raw) {
  // Stash inline code spans first so formatting rules don't touch code
  const codes = [];
  let s = escapeHtml(raw).replace(/`([^`\n]+)`/g, (_, code) => {
    const idx = codes.length;
    codes.push(`<code class="inline-code">${code}</code>`);
    return `\u0000C${idx}\u0000`;
  });

  // Images inside markdown text are shown cleanly in the message's verified image grid;
  // replace raw markdown image syntax with a subtle pill reference so no broken file:// icons appear.
  s = s.replace(/!\[([^\]]*)\]\(([^)\n]+)\)/g, (_, alt) => {
    const label = alt ? `รูป: ${alt}` : 'รูปแนบด้านล่าง';
    return `<span class="meta-chip">${label}</span>`;
  });

  // Links: [label](url)
  s = s.replace(/\[([^\]]+)\]\(([^)\n]+)\)/g, (full, label, urlRaw) => {
    const decodedUrl = urlRaw.replaceAll('&amp;', '&');
    const href = safeHref(decodedUrl);
    if (!href) {
      // Local file:// or workspace link — render cleanly as code-like filename chip
      return `<code class="inline-code">${label}</code>`;
    }
    const ext = href.startsWith('http') ? ' target="_blank" rel="noopener noreferrer"' : '';
    return `<a href="${escapeHtml(href)}"${ext}>${label}</a>`;
  });

  // Bare URLs
  s = s.replace(/(^|[\s(>])(https?:\/\/[^\s<)]+)/g, (_, pre, url) => {
    const clean = url.replace(/[.,;!?]+$/, '');
    const tail = url.slice(clean.length);
    return `${pre}<a href="${clean}" target="_blank" rel="noopener noreferrer">${clean}</a>${tail}`;
  });

  // Bold, italic, strikethrough
  s = s.replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/~~([^~\n]+)~~/g, '<del>$1</del>');
  s = s.replace(/(^|[^\w*])\*([^*\n]+)\*(?=[^\w*]|$)/g, '$1<em>$2</em>');

  // Restore inline code
  s = s.replace(/\u0000C(\d+)\u0000/g, (_, idx) => codes[Number(idx)] ?? '');
  return s;
}

function isTableSeparator(line) {
  return /^\s*\|?[\s:-]+\|[\s|:-]*\|?\s*$/.test(line) && line.includes('-');
}

function splitTableRow(line) {
  let trimmed = line.trim();
  if (trimmed.startsWith('|')) trimmed = trimmed.slice(1);
  if (trimmed.endsWith('|')) trimmed = trimmed.slice(0, -1);
  return trimmed.split('|').map((c) => c.trim());
}

export function renderMarkdown(rawText) {
  const text = String(rawText ?? '').replace(/\r\n/g, '\n');
  if (!text.trim()) return '';

  const lines = text.split('\n');
  const out = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    // Fenced code blocks (3 or 4 backticks, including carousel wrappers)
    const fenceMatch = line.match(/^(`{3,4})(.*)$/);
    if (fenceMatch) {
      const fence = fenceMatch[1];
      const lang = fenceMatch[2].trim();
      const buf = [];
      i++;
      while (i < lines.length && !lines[i].startsWith(fence)) {
        buf.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++;
      if (lang.toLowerCase() === 'carousel') {
        const slides = buf.join('\n').split(/<!--\s*slide\s*-->/i);
        out.push('<div class="md-carousel">');
        for (const sl of slides) {
          if (sl.trim()) out.push(renderMarkdown(sl));
        }
        out.push('</div>');
        continue;
      }
      const codeHtml = escapeHtml(buf.join('\n'));
      const langLabel = lang ? escapeHtml(lang) : 'code';
      out.push(
        `<div class="code-block"><div class="code-header"><span>${langLabel}</span><button type="button" class="code-copy-btn" data-copy-code="1">คัดลอก</button></div><pre><code>${codeHtml}</code></pre></div>`
      );
      continue;
    }

    // Blank line
    if (!line.trim()) {
      i++;
      continue;
    }

    // Horizontal rule
    if (/^\s*(?:---+|___+|\*\*\*+)\s*$/.test(line)) {
      out.push('<hr />');
      i++;
      continue;
    }

    // Headings
    const hMatch = line.match(/^(#{1,4})\s+(.*)$/);
    if (hMatch) {
      const lvl = hMatch[1].length;
      out.push(`<h${lvl}>${formatInline(hMatch[2])}</h${lvl}>`);
      i++;
      continue;
    }

    // Tables
    if (line.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
      const headers = splitTableRow(line);
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].includes('|') && lines[i].trim()) {
        rows.push(splitTableRow(lines[i]));
        i++;
      }
      let html = '<div class="table-wrap"><table><thead><tr>';
      for (const h of headers) html += `<th>${formatInline(h)}</th>`;
      html += '</tr></thead><tbody>';
      for (const r of rows) {
        html += '<tr>';
        for (let c = 0; c < headers.length; c++) {
          html += `<td>${formatInline(r[c] ?? '')}</td>`;
        }
        html += '</tr>';
      }
      html += '</tbody></table></div>';
      out.push(html);
      continue;
    }

    // Blockquote
    if (/^\s*>\s?/.test(line)) {
      const buf = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        buf.push(lines[i].replace(/^\s*>\s?/, ''));
        i++;
      }
      out.push(`<blockquote>${buf.map((l) => formatInline(l)).join('<br>')}</blockquote>`);
      continue;
    }

    // Unordered list
    if (/^\s*[-*+]\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*+]\s+/, ''));
        i++;
      }
      out.push(`<ul>${items.map((it) => `<li>${formatInline(it)}</li>`).join('')}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\s*\d+\.\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*\d+\.\s+/, ''));
        i++;
      }
      out.push(`<ol>${items.map((it) => `<li>${formatInline(it)}</li>`).join('')}</ol>`);
      continue;
    }

    // Paragraph (consume consecutive plain lines)
    const pBuf = [line];
    i++;
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^(`{3,4}|#{1,4}\s|\s*[-*+]\s|\s*\d+\.\s|\s*>\s?)/.test(lines[i]) &&
      !(lines[i].includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
    ) {
      pBuf.push(lines[i]);
      i++;
    }
    out.push(`<p>${pBuf.map((l) => formatInline(l)).join('<br>')}</p>`);
  }

  return out.join('');
}

export function formatBytes(bytes) {
  const n = Number(bytes || 0);
  if (n <= 0) return '';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

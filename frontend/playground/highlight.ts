// 极简代码着色：关键字、字符串、注释、数字四类，够读就行。
const KW =
  'import|from|export|const|let|var|function|return|if|else|for|while|new|await|async|class|interface|type|package|func|defer|go|nil|err|true|false|default|switch|case|break|continue|struct|map|range|try|catch|throw|typeof|void|delete|of|in|as|this'

const RE = new RegExp(
  '(\\/\\/[^\\n]*|\\/\\*[\\s\\S]*?\\*\\/|#[^\\n]*|"(?:[^"\\\\\\n]|\\\\.)*"|\'(?:[^\'\\\\\\n]|\\\\.)*\'|`(?:[^`\\\\]|\\\\.)*`)' +
    '|\\b(' + KW + ')\\b' +
    '|\\b(\\d+(?:\\.\\d+)?)\\b',
  'g',
)

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

export function hl(code: string): string {
  return esc(code).replace(RE, (m, str, kw, num) => {
    if (str) {
      const cls = str.startsWith('//') || str.startsWith('/*') || str.startsWith('#') ? 'c' : 's'
      return `<span class="tk-${cls}">${str}</span>`
    }
    if (kw) return `<span class="tk-k">${kw}</span>`
    return `<span class="tk-n">${num}</span>`
  })
}
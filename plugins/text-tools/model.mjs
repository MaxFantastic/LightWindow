export const MAX_INPUT_BYTES = 128 * 1024;
export const MAX_OUTPUT_BYTES = 768 * 1024;
function parseJson(text) {
  return JSON.parse(text, (_key, value) => {
    if (typeof value === 'number' && (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value)))) {
      const error = new Error('JSON 含超出安全精度的数值，未进行转换。请将长整数写成字符串。');
      error.name = 'JsonPrecisionError';
      throw error;
    }
    return value;
  });
}
function size(text) { return new TextEncoder().encode(text).length; }
export function statistics(text) {
  const characters = Array.from(text);
  return {
    characters: characters.length,
    withoutWhitespace: characters.filter(char => !/\s/u.test(char)).length,
    han: (text.match(/\p{Script=Han}/gu) || []).length,
    words: (text.match(/[A-Za-z]+(?:['’-][A-Za-z]+)*/g) || []).length,
    lines: text ? text.split(/\r\n|\r|\n/).length : 0,
    bytes: size(text),
  };
}
function base64Encode(text) {
  const bytes = new TextEncoder().encode(text);
  const chunks = [];
  for (let i = 0; i < bytes.length; i += 8192) chunks.push(String.fromCharCode(...bytes.subarray(i, i + 8192)));
  return btoa(chunks.join(''));
}
export function transform(kind, text) {
  if (typeof text !== 'string' || size(text) > MAX_INPUT_BYTES) throw new Error('输入最多 128 KiB，请分段处理。');
  let result;
  try {
    switch (kind) {
      case 'json-pretty': result = JSON.stringify(parseJson(text), null, 2); break;
      case 'json-minify': result = JSON.stringify(parseJson(text)); break;
      case 'unique-lines': result = [...new Set(text.split(/\r\n|\r|\n/))].join('\n'); break;
      case 'trim-lines': result = text.split(/\r\n|\r|\n/).map(line => line.trimEnd()).join('\n').trim(); break;
      case 'remove-empty': result = text.split(/\r\n|\r|\n/).filter(line => line.trim()).join('\n'); break;
      case 'url-encode': result = encodeURIComponent(text); break;
      case 'url-decode': result = decodeURIComponent(text); break;
      case 'base64-encode': result = base64Encode(text); break;
      case 'base64-decode': result = new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(atob(text.replace(/\s/g, '')), char => char.charCodeAt(0))); break;
      default: throw new Error('请选择支持的文本工具。');
    }
  } catch (error) {
    if (error.name === 'JsonPrecisionError') throw error;
    if (kind.startsWith('json-')) throw new Error('JSON 格式无效；原输入已保留。大整数请以字符串表示，避免 JSON 数值精度损失。');
    if (kind.endsWith('decode')) throw new Error('编码或 UTF-8 文本无效，原输入已保留。');
    throw error;
  }
  if (size(result) > MAX_OUTPUT_BYTES) throw new Error('结果超过 768 KiB，请缩小输入后再试。');
  return result;
}

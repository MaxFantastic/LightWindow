import { $, browser, status, action, start, element } from './panel.js';
import { MAX_INPUT_BYTES, statistics, transform } from './model.mjs';

let incoming = null;
function updateStats() {
  const text = $('#source').value;
  if (new TextEncoder().encode(text).length > MAX_INPUT_BYTES) {
    $('#stats').replaceChildren(element('span', '超过 128 KiB，请缩短输入'));
    return;
  }
  const info = statistics(text);
  $('#stats').replaceChildren(...[
    `字符 ${info.characters}`, `去空白 ${info.withoutWhitespace}`, `汉字 ${info.han}`,
    `英文词 ${info.words}`, `行 ${info.lines}`, `${(info.bytes / 1024).toFixed(1)} KiB`,
  ].map(label => element('span', label)));
}
function setInput(text) { $('#source').value = text; $('#result').value = ''; updateStats(); }
async function receiveSelection() {
  const command = await browser.takeCommand();
  if (command?.id !== 'process-selection') return;
  if ($('#source').value) {
    incoming = command.selection;
    $('#selection-confirm').hidden = false;
    status('获准选区已收到，请选择是否替换当前输入');
  } else {
    setInput(command.selection);
    status('已接收获准选区，请选择工具处理');
  }
}
$('#source').oninput = updateStats;
$('#run').onclick = () => action(() => {
  $('#result').value = '';
  const result = transform($('#operation').value, $('#source').value);
  $('#result').value = result;
  status('处理完成，原输入保留');
});
$('#clear').onclick = () => { setInput(''); incoming = null; $('#selection-confirm').hidden = true; status('已清空当前面板文本'); };
$('#replace-selection').onclick = () => {
  if (incoming !== null) setInput(incoming);
  incoming = null; $('#selection-confirm').hidden = true; status('已使用获准选区');
};
$('#keep-input').onclick = () => { incoming = null; $('#selection-confirm').hidden = true; status('保留了当前输入'); };
$('#use-result').onclick = () => {
  if (new TextEncoder().encode($('#result').value).length > MAX_INPUT_BYTES) { status('结果超过输入上限，请分段处理。', true); return; }
  setInput($('#result').value); status('结果已放回输入');
};
$('#copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText($('#result').value);
    status('已复制结果');
  } catch {
    $('#result').focus(); $('#result').select();
    status('当前环境未允许自动复制，结果已选中，请按 Ctrl+C。');
  }
};
browser.on('commands.available', () => action(receiveSelection));
await start(async () => { updateStats(); await receiveSelection(); if (!$('#source').value) status('工具已就绪'); });

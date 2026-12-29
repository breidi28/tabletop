// Run with `node --test`. Checks the parts of the page that need no browser.
const { test } = require('node:test');
const assert = require('node:assert');
const { readFileSync } = require('node:fs');

const page = readFileSync(__dirname + '/../static/index.html', 'utf8');
const pure = page.slice(page.indexOf('// pure:start'), page.indexOf('// pure:end'));
const { BILLS, split, nextSquare, spaceClass } = new Function(pure + 'return { BILLS, split, nextSquare, spaceClass };')();

test('banknotes always add up to the amount', () => {
  for (let money = 0; money <= 3000; money++) {
    assert.strictEqual(split(money).reduce((sum, n, i) => sum + n * BILLS[i], 0), money);
  }
  // 1, 5, 10, 20, 50, 100, 500
  assert.deepStrictEqual(split(1500), [5, 1, 2, 1, 1, 4, 2]);
});

test('arrow keys walk round the board', () => {
  // The bottom row's right end and the right column's bottom end, as the server lays them out.
  const start = { x: 834, y: 834, w: 130, h: 130, rot: 0 };
  const below = { x: 758, y: 834, w: 76, h: 130, rot: 0 };
  const above = { x: 861, y: 785, w: 76, h: 130, rot: 270 };
  const squares = [start, below];
  const token = { x: 889, y: 889, w: 42, h: 42 };
  assert.strictEqual(nextSquare(squares, token, [-1, 0]), below);
  assert.strictEqual(nextSquare(squares, token, [1, 0]), null);
  assert.strictEqual(nextSquare([start, above], { x: 900, y: 920, w: 42, h: 42 }, [0, -1]), above);
  assert.strictEqual(nextSquare(squares, { x: 1200, y: 500, w: 42, h: 42 }, [-1, 0]), null);
});

test('corners and the top row are styled', () => {
  assert.strictEqual(spaceClass({ w: 130, h: 130, y: 20, rot: 0 }), ' corner');
  assert.strictEqual(spaceClass({ w: 76, h: 130, y: 20, rot: 0 }), ' top');
  assert.strictEqual(spaceClass({ w: 76, h: 130, y: 834, rot: 0 }), '');
});

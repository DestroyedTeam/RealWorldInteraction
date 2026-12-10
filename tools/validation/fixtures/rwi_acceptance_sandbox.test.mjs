import test from 'node:test';
import assert from 'node:assert/strict';
import { initialState, oracle, reduce } from './rwi_acceptance_sandbox.mjs';

test('empty nonce cannot check or confirm', () => {
  const checked = reduce(initialState, { type: 'toggle_checked', checked: true });
  const submitted = reduce(checked, { type: 'submit' });
  assert.equal(checked.checked, false);
  assert.equal(checked.status, 'nonce_required');
  assert.equal(submitted.confirmed, false);
  assert.equal(oracle(submitted), 'ORACLE_REJECTED: nonce_required');
});

test('non-empty nonce confirms exactly the entered trimmed value', () => {
  const typed = reduce(initialState, { type: 'set_nonce', value: '  fixture-001  ' });
  const checked = reduce(typed, { type: 'toggle_checked', checked: true });
  const submitted = reduce(checked, { type: 'submit' });
  assert.equal(submitted.confirmed, true);
  assert.equal(oracle(submitted), 'ORACLE_CONFIRMED: fixture-001 | checked=true');
});

test('undo is deterministic and never changes the acceptance route', () => {
  const confirmed = reduce(
    reduce(reduce(initialState, { type: 'set_nonce', value: 'fixture-002' }), { type: 'toggle_checked', checked: true }),
    { type: 'submit' },
  );
  const undone = reduce(confirmed, { type: 'undo' });
  assert.deepEqual(undone, { route: 'acceptance', nonce: 'fixture-002', checked: false, confirmed: false, status: 'idle' });
  assert.equal(oracle(undone), 'ORACLE_REJECTED: idle');
});

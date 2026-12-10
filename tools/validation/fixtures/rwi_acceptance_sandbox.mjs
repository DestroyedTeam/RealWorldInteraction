export const initialState = Object.freeze({
  route: 'acceptance',
  nonce: '',
  checked: false,
  confirmed: false,
  status: 'idle',
});

function copy(state, changes) {
  return { ...state, ...changes, route: 'acceptance' };
}

export function reduce(state, event) {
  switch (event.type) {
    case 'set_nonce':
      return copy(state, {
        nonce: String(event.value ?? ''),
        checked: false,
        confirmed: false,
        status: 'idle',
      });
    case 'toggle_checked':
      if (!event.checked) {
        return copy(state, { checked: false, confirmed: false, status: 'idle' });
      }
      if (!state.nonce.trim()) {
        return copy(state, { checked: false, confirmed: false, status: 'nonce_required' });
      }
      return copy(state, { checked: true, confirmed: false, status: 'ready' });
    case 'submit':
      if (!state.nonce.trim()) {
        return copy(state, { checked: false, confirmed: false, status: 'nonce_required' });
      }
      if (!state.checked) {
        return copy(state, { confirmed: false, status: 'confirmation_required' });
      }
      return copy(state, { confirmed: true, status: 'confirmed' });
    case 'undo':
      return copy(state, { checked: false, confirmed: false, status: 'idle' });
    default:
      return copy(state, { status: 'unknown_event' });
  }
}

export function oracle(state) {
  if (state.confirmed) return `ORACLE_CONFIRMED: ${state.nonce.trim()} | checked=true`;
  return `ORACLE_REJECTED: ${state.status}`;
}

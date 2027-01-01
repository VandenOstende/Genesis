// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { getHistoryAvailability, applyHistoryAction } = require('../cb_browser_ui/src/planning_browser/historyActions');
test('empty or missing project disables history safely', () => {
    assert.deepEqual(getHistoryAvailability(undefined), {undo:false, redo:false});
    assert.deepEqual(getHistoryAvailability({undoable_history: [], redoable_history: []}), {undo:false, redo:false});
    assert.deepEqual(getHistoryAvailability({undoable_history: [{}]}), {undo:true, redo:false});
});
test('undo and redo call the original simulation API only when available', () => {
    const calls = [];
    const api = {undo: id => calls.push(['undo', id]), redo: id => calls.push(['redo', id])};
    const reset = () => calls.push(['reset']);
    assert.equal(applyHistoryAction('undo', 'a', {}, api, reset), false);
    assert.equal(applyHistoryAction('invalid', 'a', {}, api, reset), false);
    assert.equal(applyHistoryAction('undo', 'a', {undoable_history:[{}]}, api, reset), true);
    assert.equal(applyHistoryAction('redo', 'a', {redoable_history:[{}]}, api, reset), true);
    assert.deepEqual(calls, [['undo','a'],['reset'],['redo','a'],['reset']]);
});

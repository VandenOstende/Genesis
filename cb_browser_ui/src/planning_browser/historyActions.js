// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
function getHistoryAvailability(project) {
    return {
        undo: !!(project && Array.isArray(project.undoable_history) && project.undoable_history.length),
        redo: !!(project && Array.isArray(project.redoable_history) && project.redoable_history.length)
    };
}
function applyHistoryAction(action, projectId, project, api, resetGesture) {
    if (action !== 'undo' && action !== 'redo') return false;
    if (!projectId || !getHistoryAvailability(project)[action]) return false;
    api[action](projectId);
    resetGesture();
    return true;
}
module.exports = { getHistoryAvailability, applyHistoryAction };

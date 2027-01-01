// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
function readSetting(storage, storageKey, spec) {
    const fallback = spec.default;
    try {
        const raw = storage.getItem(storageKey);
        if (raw === null) return fallback;
        const value = JSON.parse(raw);
        if (spec.choices && (typeof value !== 'string' || !Object.prototype.hasOwnProperty.call(spec.choices,value))) return fallback;
        if (fallback === null || fallback === undefined) return value;
        if (typeof value !== typeof fallback || value === null || Array.isArray(value) !== Array.isArray(fallback)) return fallback;
        if (typeof value === 'number' && (!Number.isFinite(value) ||
            (typeof spec.min === 'number' && value < spec.min) ||
            (typeof spec.max === 'number' && value > spec.max))) return fallback;
        if (typeof value === 'object' && !Array.isArray(value)) {
            for (const key of Object.keys(fallback)) if (typeof value[key] !== typeof fallback[key]) return fallback;
        }
        return value;
    } catch (_) {
        return fallback;
    }
}
module.exports = { readSetting };

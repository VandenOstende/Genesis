/* SPDX-License-Identifier: AGPL-3.0-only */
const DEFAULT_REPOSITORY = 'VandenOstende/Genesis';
function repoName(value) {
    if (typeof value !== 'string' || !/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(value) || value.split('/').some(part => part === '.' || part === '..')) {
        throw new Error('Invalid GitHub repository');
    }
    return value;
}
async function loadGithubStatus(fetcher, repository, signal) {
    const repo = repoName(repository);
    const base = 'https://api.github.com/repos/' + repo;
    const get = async (path, allowMissing) => {
        const response = await fetcher(base + path, { signal, credentials: 'omit', headers: { Accept: 'application/vnd.github+json' } });
        if (allowMissing && response.status === 404) return null;
        if (!response.ok) throw new Error('GitHub returned HTTP ' + response.status);
        return response.json();
    };
    const [release, milestones] = await Promise.all([
        get('/releases/latest', true),
        get('/milestones?state=open&sort=due_on&direction=asc&per_page=100', false)
    ]);
    if (!Array.isArray(milestones)) throw new Error('Invalid GitHub milestone response');
    const m = milestones[0];
    const count = v => Number.isSafeInteger(v) && v >= 0 ? v : null;
    return {
        repository: repo,
        release: release && typeof release.tag_name === 'string' ? { tag: release.tag_name, published: release.published_at || null } : null,
        milestone: m && Number.isSafeInteger(m.number) && typeof m.title === 'string' ? {
            number: m.number, title: m.title, todo: count(m.open_issues), done: count(m.closed_issues), due: m.due_on || null
        } : null
    };
}
module.exports = { DEFAULT_REPOSITORY, repoName, loadGithubStatus };

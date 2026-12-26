import '../components/skill-page/skill-page';
import type { EscurelSkillPage } from '../components/skill-page/skill-page';
import { buildSkillPageModel } from '../shared/skillPage';
import type { Event as EscurelEvent, Instance, Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import { errorText } from '../transport/errors';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-skill-page') as EscurelSkillPage;
// One skill, one card: this app has no page or run view to open a link in.
el.hostCapabilities = [];
root.replaceChildren(el);

function eventMatchesSkill(e: EscurelEvent, skillId: string): boolean {
  if (e.label_skill === skillId) return true;
  const runnerSkill = (e.provenance?.runner as { skill?: unknown } | undefined)?.skill;
  if (typeof runnerSkill === 'string' && runnerSkill === skillId) return true;
  if (typeof e.instance_page_id === 'string') {
    const parts = e.instance_page_id.split('/');
    if (parts.includes(skillId)) return true;
  }
  return false;
}

async function fetchSkillEvents(skillId: string): Promise<EscurelEvent[]> {
  try {
    const direct = await transport.listEvents({
      label_skill: skillId,
      newest_first: true,
      limit: 8,
    });
    if (direct.events?.length) return direct.events;
  } catch {
    // Fall through to scanning escurel:run events.
  }
  try {
    const runs = await transport.listEvents({
      label_skill: 'escurel:run',
      newest_first: true,
      limit: 25,
    });
    return (runs.events ?? []).filter((e) => eventMatchesSkill(e, skillId));
  } catch {
    return [];
  }
}

function hydrateSkill(skill: Skill, instances: Instance[] = [], events: EscurelEvent[] = []): void {
  el.error = undefined;
  el.model = buildSkillPageModel(skill, instances, events);
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);

  const loadInstances = instances.length
    ? Promise.resolve(instances)
    : transport
        .listInstances(skill.id)
        .then((res) => res.instances)
        .catch(() => [] as Instance[]);

  const loadEvents = events.length ? Promise.resolve(events) : fetchSkillEvents(skill.id);

  void Promise.all([loadInstances, loadEvents]).then(([instList, evList]) => {
    if (instList.length !== instances.length || evList.length !== events.length) {
      el.model = buildSkillPageModel(skill, instList, evList);
      transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
    }
  });
}

transport.onToolResult((result) => {
  if (result.error) {
    el.error = result.error.message;
    return;
  }
  const data = result.data as { skill?: Skill } | Skill | null;
  const skill = data && 'skill' in data && data.skill ? data.skill : (data as Skill | null);
  if (skill && typeof skill.id === 'string') hydrateSkill(skill);
});

transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  const skillId = typeof args.skill_id === 'string' ? args.skill_id : undefined;
  if (!skillId) return;
  void transport
    .listSkills()
    .then((skills) => {
      const match = skills.find((s) => s.id === skillId);
      if (match) hydrateSkill(match);
      else el.error = `There is no skill named ${skillId}.`;
    })
    .catch((err) => {
      el.error = errorText(err);
    });
});

void transport.initialize({ name: 'escurel-skill', version: '0.1.0' }).catch(() => undefined);

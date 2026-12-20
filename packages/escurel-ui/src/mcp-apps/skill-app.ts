import '../components/skill-page/skill-page';
import type { EscurelSkillPage } from '../components/skill-page/skill-page';
import { buildSkillPageModel } from '../shared/skillPage';
import type { Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import { unwrapMcpToolResult } from '../transport/types';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-skill-page') as EscurelSkillPage;
root.replaceChildren(el);

function hydrateSkill(skill: Skill): void {
  el.model = buildSkillPageModel(skill, [], []);
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
}

transport.onToolResult((params) => {
  const data = unwrapMcpToolResult<{ skill?: Skill } | Skill>(params);
  const skill = 'skill' in data && data.skill ? data.skill : (data as Skill);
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
    })
    .catch((err) => {
      el.error = err instanceof Error ? err.message : String(err);
    });
});

void transport.initialize({ name: 'escurel-skill', version: '0.1.0' }).catch(() => undefined);

import * as codex from "./lib/integrations/harness/providers/codex/codex";
import * as claude from "./lib/integrations/harness/providers/claude/claude";
import * as cursor from "./lib/integrations/harness/providers/cursor/cursor";
import * as grok from "./lib/integrations/harness/providers/grok/grok";
import * as opencode from "./lib/integrations/harness/providers/opencode/opencode";
import * as pi from "./lib/integrations/harness/providers/pi/pi";
import * as omp from "./lib/integrations/harness/providers/omp/omp";
import * as fx from "./lib/integrations/harness/providers/fx/fx";
import * as hermes from "./lib/integrations/harness/providers/hermes/hermes";
import * as antigravity from "./lib/integrations/harness/providers/antigravity/antigravity";
import * as devin from "./lib/integrations/harness/providers/devin/devin";
import type {
  SendTurnInput,
  CompactContextInput,
  ApprovalDecision,
} from "./lib/integrations/harness/core/types";
import type { UserQuestionReply } from "./lib/domain/session/user-question";
import type { RemoteProvider } from "./lib/domain/remote/protocol";
import type { GeneratedSessionTitle } from "./lib/domain/session/generated-title";
import { generateCodexSessionTitle } from "./lib/integrations/harness/providers/codex/codex-title";
import { generateClaudeSessionTitle } from "./lib/integrations/harness/providers/claude/claude-title";
import { generateCodexBranchName } from "./lib/integrations/harness/providers/codex/codex-git";
import { generateClaudeBranchName } from "./lib/integrations/harness/providers/claude/claude-git";
import { generateCursorSessionTitle } from "./lib/integrations/harness/providers/cursor/cursor-title";
import { generateGrokSessionTitle } from "./lib/integrations/harness/providers/grok/grok-title";
import { generateOpenCodeSessionTitle } from "./lib/integrations/harness/providers/opencode/opencode-title";
import {
  generatePiSessionTitle,
  generateOmpSessionTitle,
} from "./lib/integrations/harness/providers/pi/pi-title";
import {
  PI_FLAVOR,
  OMP_FLAVOR,
} from "./lib/integrations/harness/providers/pi/pi-flavor";
import { respondQuestion as respondPiQuestion } from "./lib/integrations/harness/providers/pi/pi-family";

export interface HostProvider {
  send(input: SendTurnInput): Promise<void>;
  compact?(input: CompactContextInput): Promise<void>;
  cancel(id: string): Promise<void>;
  stop(id: string): Promise<void>;
  bind(id: string, providerId: string, cwd: string): void;
  approve(id: string, request: number, decision: ApprovalDecision): void;
  answer(id: string, request: number, reply: UserQuestionReply): void;
  generateTitle?(input: {
    sessionId: string;
    cwd: string;
    message: string;
  }): Promise<GeneratedSessionTitle | null>;
  generateBranchName?(cwd: string, message: string): Promise<string | null>;
}

export const hostProviders: Record<RemoteProvider, HostProvider> = {
  codex: {
    send: codex.sendCodexTurn,
    compact: codex.compactCodexContext,
    cancel: codex.cancelCodexTurn,
    stop: codex.forgetCodexSession,
    bind: codex.bindCodexSession,
    approve: codex.respondCodexApproval,
    answer: codex.respondCodexQuestion,
    generateTitle: generateCodexSessionTitle,
    generateBranchName: generateCodexBranchName,
  },
  claude: {
    send: claude.sendClaudeTurn,
    compact: claude.compactClaudeContext,
    cancel: claude.cancelClaudeTurn,
    stop: claude.forgetClaudeSession,
    bind: claude.bindClaudeSession,
    approve: claude.respondClaudeApproval,
    answer: claude.respondClaudeQuestion,
    generateTitle: generateClaudeSessionTitle,
    generateBranchName: generateClaudeBranchName,
  },
  cursor: {
    send: cursor.sendCursorTurn,
    cancel: cursor.cancelCursorTurn,
    stop: cursor.forgetCursorSession,
    bind: cursor.bindCursorSession,
    approve: cursor.respondCursorApproval,
    answer: cursor.respondCursorQuestion,
    generateTitle: generateCursorSessionTitle,
  },
  grok: {
    send: grok.sendGrokTurn,
    compact: grok.compactGrokContext,
    cancel: grok.cancelGrokTurn,
    stop: grok.forgetGrokSession,
    bind: grok.bindGrokSession,
    approve: grok.respondGrokApproval,
    answer: grok.respondGrokQuestion,
    generateTitle: generateGrokSessionTitle,
  },
  opencode: {
    send: opencode.sendOpenCodeTurn,
    compact: opencode.compactOpenCodeContext,
    cancel: opencode.cancelOpenCodeTurn,
    stop: opencode.forgetOpenCodeSession,
    bind: opencode.bindOpenCodeSession,
    approve: opencode.respondOpenCodeApproval,
    answer: opencode.respondOpenCodeQuestion,
    generateTitle: generateOpenCodeSessionTitle,
  },
  pi: {
    send: pi.sendPiTurn,
    compact: pi.compactPiContext,
    cancel: pi.cancelPiTurn,
    stop: pi.forgetPiSession,
    bind: pi.bindPiSession,
    approve: pi.respondPiApproval,
    answer: (id, request, reply) =>
      respondPiQuestion(PI_FLAVOR, id, request, reply),
    generateTitle: generatePiSessionTitle,
  },
  omp: {
    send: omp.sendOmpTurn,
    compact: omp.compactOmpContext,
    cancel: omp.cancelOmpTurn,
    stop: omp.forgetOmpSession,
    bind: omp.bindOmpSession,
    approve: omp.respondOmpApproval,
    answer: (id, request, reply) =>
      respondPiQuestion(OMP_FLAVOR, id, request, reply),
    generateTitle: generateOmpSessionTitle,
  },
  fx: {
    send: fx.sendFxTurn,
    cancel: fx.cancelFxTurn,
    stop: fx.forgetFxSession,
    bind: fx.bindFxSession,
    approve: fx.respondFxApproval,
    answer: unsupportedQuestion,
  },
  hermes: {
    send: hermes.sendHermesTurn,
    cancel: hermes.cancelHermesTurn,
    stop: hermes.forgetHermesSession,
    bind: hermes.bindHermesSession,
    approve: hermes.respondHermesApproval,
    answer: unsupportedQuestion,
  },
  antigravity: {
    send: antigravity.sendAntigravityTurn,
    cancel: antigravity.cancelAntigravityTurn,
    stop: antigravity.forgetAntigravitySession,
    bind: antigravity.bindAntigravitySession,
    approve: antigravity.respondAntigravityApproval,
    answer: unsupportedQuestion,
  },
  devin: {
    send: devin.sendDevinTurn,
    compact: devin.compactDevinContext,
    cancel: devin.cancelDevinTurn,
    stop: devin.forgetDevinSession,
    bind: devin.bindDevinSession,
    approve: devin.respondDevinApproval,
    answer: unsupportedQuestion,
    generateTitle: ({ sessionId }) =>
      devin
        .waitForDevinSessionTitle(sessionId)
        .then((title) => (title ? { title, workItem: null } : null)),
  },
};

function unsupportedQuestion(): never {
  throw new Error("This provider does not support questions");
}

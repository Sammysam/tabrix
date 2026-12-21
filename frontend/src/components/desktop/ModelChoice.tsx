import { CheckCircle2, Cpu, TriangleAlert } from 'lucide-react';
import { formatSize, type AssistantStatus } from '../../lib/assistant';

/** This PC's processor threads, memory and free disk in a line. */
export function pcLine(pc: AssistantStatus['pc']) {
  if (!pc) return 'Could not be checked';
  return [
    `${pc.threads} processor threads`,
    pc.memoryGb != null ? `${pc.memoryGb} GB memory` : null,
    pc.freeDiskGb != null ? `${pc.freeDiskGb} GB free disk` : null,
    pc.avx2 === false ? 'no AVX2' : null,
  ].filter(Boolean).join(' · ');
}

/**
 * D94: the Ask Tabby models side by side — size, memory, the specs each needs, how this PC suits
 * it and which one is recommended for it. A model this PC is below the minimum for can't be chosen.
 */
export default function ModelChoice({
  status,
  selected,
  onSelect,
  disabled,
}: {
  status: AssistantStatus;
  selected: string;
  onSelect: (id: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="space-y-2" role="radiogroup" aria-label="AI model" data-testid="ai-models">
      {status.models.map((m) => {
        const recommended = m.id === status.recommendedModel;
        const below = m.fits === 'below';
        const chosen = m.id === selected;
        const inUse = m.id === status.modelId && m.installed;
        return (
          <label
            key={m.id}
            className={`block border rounded-lg px-3 py-2.5 ${chosen ? 'border-orange-500 bg-orange-50' : 'border-gray-200'} ${below || disabled ? 'opacity-60' : 'cursor-pointer hover:border-orange-300'}`}
            data-testid={`ai-model-${m.id}`}
          >
            <div className="flex items-start gap-3">
              <input type="radio" name="ai-model" className="mt-1" checked={chosen} disabled={below || disabled}
                onChange={() => onSelect(m.id)} />
              <div className="flex-1 min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-semibold text-gray-900">{m.name}</span>
                  <span className="text-xs text-gray-500">{m.label}</span>
                  {recommended && (
                    <span className="inline-flex items-center gap-1 text-xs font-medium text-green-800 bg-green-100 rounded-full px-2 py-0.5" data-testid="ai-model-recommended">
                      <CheckCircle2 size={12} /> Recommended for this PC
                    </span>
                  )}
                  {m.installed && (
                    <span className="text-xs font-medium text-gray-700 bg-gray-100 rounded-full px-2 py-0.5">{inUse ? 'Downloaded · in use' : 'Downloaded'}</span>
                  )}
                </div>
                <p className="text-xs text-gray-600 mt-0.5">{m.note}</p>
                <p className="text-xs text-gray-600 mt-1">
                  <b>{formatSize(m.sizeBytes)}</b> download · about <b>{m.memoryGb} GB</b> of memory while answering
                </p>
                <table className="text-xs mt-1.5">
                  <tbody>
                    <tr><td className="pr-3 py-0.5 text-gray-500 align-top whitespace-nowrap">Minimum</td><td className="py-0.5">{m.minimum}</td></tr>
                    <tr><td className="pr-3 py-0.5 text-gray-500 align-top whitespace-nowrap">Recommended</td><td className="py-0.5">{m.recommended}</td></tr>
                  </tbody>
                </table>
                {m.fits && (
                  <p className={`text-xs mt-1 inline-flex items-center gap-1 font-medium ${m.fits === 'recommended' ? 'text-green-700' : m.fits === 'minimum' ? 'text-amber-700' : 'text-red-700'}`}>
                    {m.fits === 'recommended' ? <><CheckCircle2 size={12} /> This PC meets the recommended specs</>
                      : m.fits === 'minimum' ? <><TriangleAlert size={12} /> This PC meets the minimum: answers will be slower</>
                        : <><TriangleAlert size={12} /> This PC is below the minimum for this model</>}
                  </p>
                )}
              </div>
            </div>
          </label>
        );
      })}
      <p className="text-xs text-gray-600 flex items-center gap-1.5 pt-1" data-testid="ai-setup-pc">
        <Cpu size={13} className="text-gray-500" /> This PC: {pcLine(status.pc)}
      </p>
    </div>
  );
}

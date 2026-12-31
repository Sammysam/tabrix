import { SOURCE_NAMES, type AssistantModel, type DownloadSource } from '../../lib/assistant';

/**
 * Where to download the AI model from: Hugging Face or Cloudflare. Both give the same files, and
 * Tabrix checks each one against the same checksum. A site the chosen model isn't on yet is shown
 * but can't be picked.
 */
export default function SourceChoice({ model, value, onChange, disabled }: {
  model: AssistantModel | undefined;
  value: DownloadSource;
  onChange: (s: DownloadSource) => void;
  disabled?: boolean;
}) {
  const sources: DownloadSource[] = ['huggingface', 'cloudflare'];
  const has = (s: DownloadSource) => (model?.sources ?? ['huggingface']).includes(s);
  return (
    <fieldset data-testid="ai-source">
      <legend className="font-medium text-gray-900 mb-1 text-sm">Download from</legend>
      <div className="flex flex-wrap gap-x-6 gap-y-1">
        {sources.map((s) => (
          <label key={s} className={`inline-flex items-center gap-2 text-sm ${has(s) ? '' : 'text-gray-400'}`}>
            <input type="radio" name="ai-source" value={s} checked={value === s} disabled={disabled || !has(s)}
              onChange={() => onChange(s)} data-testid={`ai-source-${s}`} />
            {SOURCE_NAMES[s]}
            {!has(s) && <span className="text-xs">(not available for {model?.name ?? 'this model'} yet)</span>}
          </label>
        ))}
      </div>
      <p className="text-xs text-gray-500 mt-1">Same model from either site; Tabrix checks every file before using it.</p>
    </fieldset>
  );
}

import type { ReactNode } from 'react';

interface PageHeaderProps {
  title: string;
  subtitle?: string;
  action?: ReactNode;
}

export default function PageHeader({ title, subtitle, action }: PageHeaderProps) {
  return (
    // When the actions (dates, buttons) don't fit beside the title — a narrow window, or the AI
    // pane open — they move to their own line instead of squeezing the title into a thin column.
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 mb-3 pb-2.5 border-b border-[#e5e5e5]">
      <div className="flex-[1_0_14rem] min-w-0">
        <h1 className="text-[1.3125rem] leading-7 font-semibold tracking-[-0.01em] text-[#1b1b1b]">{title}</h1>
        {subtitle && <p className="text-[0.8125rem] text-gray-500 mt-0.5">{subtitle}</p>}
      </div>
      {action && <div className="flex flex-wrap items-center gap-2">{action}</div>}
    </div>
  );
}

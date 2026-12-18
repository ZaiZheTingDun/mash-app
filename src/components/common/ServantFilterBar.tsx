const SERVANT_FILTER_RARITY_OPTIONS = [null, 5, 4, 3, 2, 1] as const;

export interface ServantFilterClassOption {
  value: string;
  label: string;
  icon: string;
  selectedIcon: string;
}

interface ServantFilterBarProps {
  classOptions: readonly ServantFilterClassOption[];
  classFilter: string;
  onClassFilterChange: (value: string) => void;
  rarityFilter: number | null;
  onRarityFilterChange: (rarity: number | null) => void;
  rarityOptions?: readonly (number | null)[];
  disabled?: boolean;
  className?: string;
}

export function ServantFilterBar({
  classOptions,
  classFilter,
  onClassFilterChange,
  rarityFilter,
  onRarityFilterChange,
  rarityOptions = SERVANT_FILTER_RARITY_OPTIONS,
  disabled = false,
  className,
}: ServantFilterBarProps) {
  return (
    <div className={`servant-filter-row${className ? ` ${className}` : ""}`}>
      <div
        className="servant-class-filter-grid"
        role="group"
        aria-label="职阶筛选"
      >
        {classOptions.map((option) => {
          const selected = classFilter === option.value;
          return (
            <button
              key={option.value || "all"}
              type="button"
              className="servant-class-filter-button"
              aria-label={option.label}
              aria-pressed={selected}
              title={option.label}
              disabled={disabled}
              onClick={() => onClassFilterChange(option.value)}
            >
              <img
                className="servant-class-filter-icon silver"
                src={option.icon}
                alt=""
              />
              <img
                className="servant-class-filter-icon gold"
                src={option.selectedIcon}
                alt=""
              />
            </button>
          );
        })}
      </div>
      <div
        className="servant-rarity-filter-grid"
        role="group"
        aria-label="稀有度筛选"
      >
        {rarityOptions.map((rarity) => {
          const selected = rarityFilter === rarity;
          const label = rarity === null ? "全部稀有度" : `★${rarity}`;
          return (
            <button
              key={rarity ?? "all"}
              type="button"
              className={`servant-rarity-filter-button${selected ? " selected" : ""}`}
              aria-label={label}
              aria-pressed={selected}
              title={label}
              disabled={disabled}
              onClick={() => onRarityFilterChange(rarity)}
            >
              {rarity === null ? "全部" : `★${rarity}`}
            </button>
          );
        })}
      </div>
    </div>
  );
}

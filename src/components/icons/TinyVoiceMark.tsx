const TinyVoiceMark = ({
  width = 24,
  height = 24,
  variant = "dark",
  className = "",
}: {
  width?: number;
  height?: number;
  variant?: "dark" | "light";
  className?: string;
}) => {
  const isLight = variant === "light";
  const gradId = isLight ? "tv-spark-bar-light" : "tv-spark-bar-dark";
  return (
    <svg
      width={width}
      height={height}
      viewBox="0 0 1024 1024"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          {isLight ? (
            <>
              <stop offset="0%" stopColor="#3F3F46" />
              <stop offset="55%" stopColor="#18181B" />
              <stop offset="100%" stopColor="#09090B" />
            </>
          ) : (
            <>
              <stop offset="0%" stopColor="#FFFFFF" />
              <stop offset="52%" stopColor="#D4D4D8" />
              <stop offset="100%" stopColor="#71717A" />
            </>
          )}
        </linearGradient>
      </defs>
      <rect
        width="1024"
        height="1024"
        rx="224"
        fill={isLight ? "#F8FAFC" : "#111214"}
      />
      <rect x="246" y="438" width="72" height="148" rx="36" fill={`url(#${gradId})`} />
      <rect x="361" y="318" width="72" height="388" rx="36" fill={`url(#${gradId})`} />
      <rect x="476" y="198" width="72" height="628" rx="36" fill={`url(#${gradId})`} />
      <rect x="591" y="318" width="72" height="388" rx="36" fill={`url(#${gradId})`} />
      <rect x="706" y="438" width="72" height="148" rx="36" fill={`url(#${gradId})`} />
    </svg>
  );
};

export default TinyVoiceMark;

# Run in a fresh capture directory with the pinned AArch64 ELF. Save exact QueryView slices from the entry registers.
set pagination off
set confirm off
set print thread-events off
set language c
set $hit=0
set env RAYON_NUM_THREADS 1
break *_RNvXNtNtNtNtNtCs2CSaf3xtPcQ_18ryo_query_language8outbound6syntax8adapters6winnow7adapterNtB2_19SyntaxWinnowAdapterNtNtB8_9interface10SyntaxPort4read
commands
silent
printf "RYOQL SOURCE %ld 4read\n", $x2
eval "dump binary memory %ld.bytes $x1 $x1+$x2", $hit
set $hit=$hit+1
printf "\nEND RYOQL SOURCE\n"
continue
end
break *_RNvXNtNtNtNtNtCs2CSaf3xtPcQ_18ryo_query_language8outbound6syntax8adapters6winnow7adapterNtB2_19SyntaxWinnowAdapterNtNtB8_9interface10SyntaxPort13read_fragment
commands
silent
printf "RYOQL SOURCE %ld 13read_fragment\n", $x3
eval "dump binary memory %ld.bytes $x2 $x2+$x3", $hit
set $hit=$hit+1
printf "\nEND RYOQL SOURCE\n"
continue
end
run

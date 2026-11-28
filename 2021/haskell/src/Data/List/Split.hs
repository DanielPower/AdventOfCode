-- The two functions these solutions used from the `split` package, so they
-- build with GHC alone.
module Data.List.Split (splitWhen, chunksOf) where

splitWhen :: (a -> Bool) -> [a] -> [[a]]
splitWhen p xs = case break p xs of
  (chunk, []) -> [chunk]
  (chunk, _ : rest) -> chunk : splitWhen p rest

chunksOf :: Int -> [a] -> [[a]]
chunksOf _ [] = []
chunksOf n xs = take n xs : chunksOf n (drop n xs)

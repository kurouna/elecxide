;; 注釈
(ns app.core
  (:require [clojure.string :as str]))

(def limit 10)

(defn add
  "説明"
  [a b]
  (if (nil? a) nil (+ a b)))

(defmacro when-x [x] `(when ~x true))

(defprotocol Shape (area [this]))

(defrecord Circle [radius]
  Shape
  (area [_] (* radius 1.5)))

(println "日本" {:key \a} @state)
